use std::fs;
use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use qrcode::render::svg;
use qrcode::QrCode;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

use crate::config::AppConfig;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("failed to read auth secret at {path}: {source}")]
    ReadSecret {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to write auth secret at {path}: {source}")]
    WriteSecret {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid authorization token")]
    InvalidToken,
    #[error("invalid bearer header")]
    InvalidBearer,
    #[error("authorization token is expired")]
    ExpiredToken,
}

#[derive(Clone, Debug)]
pub struct AuthManager {
    secret: Vec<u8>,
    secret_path: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AppToken {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub revoked: bool,
}

impl AuthManager {
    pub fn load_or_create(config_dir: Option<&Path>) -> Result<Self, AuthError> {
        let secret_path = secret_path_for(config_dir);

        if let Some(parent) = secret_path.parent() {
            fs::create_dir_all(parent).map_err(|source| AuthError::WriteSecret {
                path: secret_path.clone(),
                source,
            })?;
        }

        let secret = match fs::read(&secret_path) {
            Ok(bytes) if !bytes.is_empty() => bytes,
            Ok(_) => {
                let mut bytes = vec![0_u8; 32];
                rand::thread_rng().fill_bytes(&mut bytes);
                fs::write(&secret_path, &bytes).map_err(|source| AuthError::WriteSecret {
                    path: secret_path.clone(),
                    source,
                })?;
                bytes
            }
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                let mut bytes = vec![0_u8; 32];
                rand::thread_rng().fill_bytes(&mut bytes);
                fs::write(&secret_path, &bytes).map_err(|write_source| AuthError::WriteSecret {
                    path: secret_path.clone(),
                    source: write_source,
                })?;
                bytes
            }
            Err(source) => {
                return Err(AuthError::ReadSecret {
                    path: secret_path,
                    source,
                });
            }
        };

        Ok(Self {
            secret,
            secret_path,
        })
    }

    pub fn sign_setup_token(&self, config: &AppConfig) -> String {
        let payload = json!({
            "name": config.branding.name,
            "primary_color": config.branding.primary_color,
            "setup_secret": URL_SAFE_NO_PAD.encode(&self.secret),
        });

        let jwt = self.sign_jwt(payload.to_string().as_bytes());
        format!("cloud-shell://pair?token={jwt}")
    }

    pub fn issue_app_token(
        &self,
        name: &str,
        config: &AppConfig,
    ) -> Result<(String, AppToken), AuthError> {
        let mut id_bytes = [0_u8; 16];
        rand::thread_rng().fill_bytes(&mut id_bytes);
        let id = URL_SAFE_NO_PAD.encode(id_bytes);
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let expires_at = created_at.saturating_add(60 * 60 * 24 * 365);
        let payload = json!({
            "name": config.branding.name,
            "primary_color": config.branding.primary_color,
            "app_name": name,
            "token_id": id,
            "exp": expires_at,
            "setup_secret": URL_SAFE_NO_PAD.encode(&self.secret),
        });
        let jwt = self.sign_jwt(payload.to_string().as_bytes());
        let record = AppToken {
            id: id.clone(),
            name: name.to_string(),
            created_at,
            revoked: false,
        };
        self.save_app_token(record.clone())?;
        Ok((format!("cloud-shell://pair?token={jwt}"), record))
    }

    pub fn list_app_tokens(&self) -> Result<Vec<AppToken>, AuthError> {
        let path = self.app_tokens_path();
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => return Err(AuthError::ReadSecret { path, source }),
        };
        serde_json::from_str::<Vec<AppToken>>(&contents).map_err(|_| AuthError::InvalidToken)
    }

    pub fn revoke_app_token(&self, id: &str) -> Result<bool, AuthError> {
        let mut tokens = self.list_app_tokens()?;
        let mut changed = false;
        for token in &mut tokens {
            if token.id == id && !token.revoked {
                token.revoked = true;
                changed = true;
            }
        }
        if changed {
            self.write_app_tokens(&tokens)?;
        }
        Ok(changed)
    }

    pub fn setup_qr_svg(&self, setup_token: &str) -> String {
        QrCode::new(setup_token)
            .map(|code| {
                code.render::<svg::Color>()
                    .min_dimensions(220, 220)
                    .max_dimensions(220, 220)
                    .build()
            })
            .unwrap_or_else(|_| String::new())
    }

    fn app_tokens_path(&self) -> PathBuf {
        self.secret_path.with_file_name("app-tokens.json")
    }

    fn save_app_token(&self, token: AppToken) -> Result<(), AuthError> {
        let mut tokens = self.list_app_tokens()?;
        tokens.push(token);
        self.write_app_tokens(&tokens)
    }

    fn write_app_tokens(&self, tokens: &[AppToken]) -> Result<(), AuthError> {
        let path = self.app_tokens_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| AuthError::WriteSecret {
                path: path.clone(),
                source,
            })?;
        }
        let contents = serde_json::to_vec_pretty(tokens).map_err(|_| AuthError::InvalidToken)?;
        fs::write(path, contents).map_err(|source| AuthError::WriteSecret {
            path: self.app_tokens_path(),
            source,
        })
    }

    pub fn rotate_secret(&mut self) -> Result<(), AuthError> {
        let mut bytes = vec![0_u8; 32];
        rand::thread_rng().fill_bytes(&mut bytes);
        fs::write(&self.secret_path, &bytes).map_err(|source| AuthError::WriteSecret {
            path: self.secret_path.clone(),
            source,
        })?;
        self.secret = bytes;
        Ok(())
    }

    pub fn sign_bearer_token(&self, payload: &[u8]) -> String {
        self.sign_jwt(payload)
    }

    pub fn verify_bearer(&self, authorization: &str) -> Result<(), AuthError> {
        let token = authorization
            .strip_prefix("Bearer ")
            .ok_or(AuthError::InvalidBearer)?;

        let mut parts = token.split('.');
        let header = parts.next().ok_or(AuthError::InvalidToken)?;
        let payload = parts.next().ok_or(AuthError::InvalidToken)?;
        let signature = parts.next().ok_or(AuthError::InvalidToken)?;

        if parts.next().is_some() {
            return Err(AuthError::InvalidToken);
        }

        let signing_input = format!("{header}.{payload}");
        let expected_signature = self.sign_bytes(signing_input.as_bytes());
        let provided_signature = URL_SAFE_NO_PAD
            .decode(signature)
            .map_err(|_| AuthError::InvalidToken)?;

        if expected_signature != provided_signature {
            return Err(AuthError::InvalidToken);
        }

        if let Ok(payload_bytes) = URL_SAFE_NO_PAD.decode(payload) {
            if let Ok(payload_json) = serde_json::from_slice::<serde_json::Value>(&payload_bytes) {
                if let Some(exp) = payload_json.get("exp").and_then(Value::as_u64) {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    if exp <= now {
                        return Err(AuthError::ExpiredToken);
                    }
                }
                if let Some(token_id) = payload_json.get("token_id").and_then(Value::as_str) {
                    let tokens = self.list_app_tokens().unwrap_or_default();
                    let active = tokens
                        .iter()
                        .any(|token| token.id == token_id && !token.revoked);
                    if !active {
                        return Err(AuthError::InvalidToken);
                    }
                }
            }
        }

        Ok(())
    }

    fn sign_jwt(&self, payload: &[u8]) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(payload);
        let signing_input = format!("{header}.{payload}");
        let signature = URL_SAFE_NO_PAD.encode(self.sign_bytes(signing_input.as_bytes()));
        format!("{header}.{payload}.{signature}")
    }

    fn sign_bytes(&self, data: &[u8]) -> Vec<u8> {
        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("secret length is valid");
        mac.update(data);
        mac.finalize().into_bytes().to_vec()
    }

    pub fn secret_path(&self) -> &Path {
        &self.secret_path
    }
}

pub fn setup_token_for_config(
    config: &AppConfig,
    config_dir: Option<&Path>,
) -> Result<String, AuthError> {
    let manager = AuthManager::load_or_create(config_dir)?;
    Ok(manager.sign_setup_token(config))
}

fn secret_path_for(config_dir: Option<&Path>) -> PathBuf {
    config_dir
        .map(|base| base.join(".cloud-shell/auth.secret"))
        .unwrap_or_else(|| PathBuf::from(".cloud-shell/auth.secret"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, Branding, CustomEndpoint, TunnelSettings};

    #[test]
    fn rotating_secret_changes_the_setup_token() {
        let tempdir = tempfile::tempdir().expect("tempdir should be created");
        let config = AppConfig {
            branding: Branding {
                name: "api_basement".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![],
            storage_dir: None,
            custom_endpoints: vec![CustomEndpoint {
                method: "GET".to_string(),
                path: "/api/v1/items".to_string(),
                sql_query: "SELECT 1;".to_string(),
            }],
            cors_origins: vec![],
            tunnel: TunnelSettings::default(),
            app_packs: vec![],
            compatibility_routes: vec![],
        };

        let mut manager = AuthManager::load_or_create(Some(tempdir.path()))
            .expect("auth manager should initialize");
        let first = manager.sign_setup_token(&config);

        manager.rotate_secret().expect("secret should rotate");
        let second = manager.sign_setup_token(&config);

        assert_ne!(first, second);
        assert!(manager.secret_path().exists());
    }

    #[test]
    fn bearer_token_validation_covers_success_missing_invalid_and_expired_tokens() {
        let tempdir = tempfile::tempdir().expect("tempdir should create");
        let manager =
            AuthManager::load_or_create(Some(tempdir.path())).expect("auth manager should load");

        let token = manager.sign_bearer_token(br#"{"role":"admin"}"#);
        assert!(manager.verify_bearer(&format!("Bearer {token}")).is_ok());

        assert!(matches!(
            manager.verify_bearer(""),
            Err(AuthError::InvalidBearer)
        ));
        assert!(matches!(
            manager.verify_bearer("Basic abc"),
            Err(AuthError::InvalidBearer)
        ));
        assert!(matches!(
            manager.verify_bearer("Bearer invalid.token.value"),
            Err(AuthError::InvalidToken)
        ));

        let expired = manager.sign_bearer_token(br#"{"exp":1}"#);
        assert!(matches!(
            manager.verify_bearer(&format!("Bearer {expired}")),
            Err(AuthError::ExpiredToken)
        ));
    }

    #[test]
    fn named_app_tokens_can_be_verified_and_revoked() {
        let tempdir = tempfile::tempdir().expect("tempdir should create");
        let config = AppConfig {
            branding: Branding {
                name: "api_basement".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![],
            storage_dir: None,
            custom_endpoints: vec![],
            cors_origins: vec![],
            tunnel: TunnelSettings::default(),
            app_packs: vec![],
            compatibility_routes: vec![],
        };
        let manager = AuthManager::load_or_create(Some(tempdir.path()))
            .expect("auth manager should initialize");
        let (setup_token, record) = manager
            .issue_app_token("Ian's Phone - LocalListener", &config)
            .expect("named app token should issue");
        let jwt = setup_token
            .split_once("token=")
            .map(|(_, token)| token)
            .expect("setup token should contain jwt");

        assert!(manager.verify_bearer(&format!("Bearer {jwt}")).is_ok());
        assert_eq!(manager.list_app_tokens().unwrap().len(), 1);
        assert!(manager.revoke_app_token(&record.id).unwrap());
        assert!(matches!(
            manager.verify_bearer(&format!("Bearer {jwt}")),
            Err(AuthError::InvalidToken)
        ));
    }

    #[test]
    fn secret_read_and_write_failures_are_distinct() {
        let tempdir = tempfile::tempdir().expect("tempdir should create");
        fs::create_dir_all(tempdir.path().join(".cloud-shell/auth.secret")).unwrap();
        let read_error =
            AuthManager::load_or_create(Some(tempdir.path())).expect_err("read should fail");
        assert!(matches!(
            read_error,
            AuthError::ReadSecret { path, .. }
                if path == tempdir.path().join(".cloud-shell/auth.secret")
        ));

        let write_tempdir = tempfile::tempdir().expect("tempdir should create");
        fs::write(write_tempdir.path().join(".cloud-shell"), "blocked").unwrap();
        let write_error =
            AuthManager::load_or_create(Some(write_tempdir.path())).expect_err("write should fail");
        assert!(matches!(write_error, AuthError::WriteSecret { .. }));
    }
}

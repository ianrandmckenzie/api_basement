use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub branding: Branding,
    pub custom_css_path: PathBuf,
    pub schema_paths: Vec<PathBuf>,
    #[serde(default)]
    pub storage_dir: Option<PathBuf>,
    #[serde(default)]
    pub custom_endpoints: Vec<CustomEndpoint>,
    #[serde(default)]
    pub tunnel: TunnelSettings,
    #[serde(default)]
    pub cors_origins: Vec<String>,
    #[serde(default)]
    pub app_packs: Vec<String>,
    #[serde(default)]
    pub compatibility_routes: Vec<CompatibilityRoute>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Branding {
    pub name: String,
    pub primary_color: String,
    pub logo_path: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CustomEndpoint {
    pub method: String,
    pub path: String,
    pub sql_query: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompatibilityRoute {
    pub alias: String,
    pub collection: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TunnelSettings {
    pub domain: Option<String>,
    pub subdomain: Option<String>,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    pub mode: Option<String>,
    pub tailscale_hostname: Option<String>,
    pub cloudflared_token: Option<String>,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file {path}: {source}")]
    ReadConfig {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse config file {path}: {source}")]
    ParseConfig {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

impl AppConfig {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            create_default_workspace(path).map_err(|source| ConfigError::ReadConfig {
                path: path.to_path_buf(),
                source,
            })?;
        }

        let contents = fs::read_to_string(path).map_err(|source| ConfigError::ReadConfig {
            path: path.to_path_buf(),
            source,
        })?;

        serde_json::from_str(&contents).map_err(|source| ConfigError::ParseConfig {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn tunnel_domain(&self) -> &str {
        self.tunnel.domain.as_deref().unwrap_or("cloud-shell.dev")
    }

    pub fn tunnel_subdomain(&self) -> &str {
        self.tunnel.subdomain.as_deref().unwrap_or("local")
    }
}

fn create_default_workspace(config_path: &Path) -> Result<(), std::io::Error> {
    let base_dir = config_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(base_dir.join("assets"))?;
    fs::create_dir_all(base_dir.join("styles"))?;
    fs::create_dir_all(base_dir.join("schemas"))?;

    fs::write(
        base_dir.join("assets/logo.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect width="1" height="1" rx=".12" fill="#0ea5e9"/></svg>"##,
    )?;
    fs::write(
        base_dir.join("styles/custom.css"),
        ":root { --accent: #0ea5e9; }\n",
    )?;

    let object_schema = serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Objects",
        "type": "object",
        "properties": {
            "id": { "type": "string" },
            "name": { "type": "string" }
        },
        "required": ["name"],
        "additionalProperties": true,
        "x-file-upload": true
    });
    fs::write(
        base_dir.join("schemas/object.schema.json"),
        serde_json::to_string_pretty(&object_schema).unwrap_or_else(|_| "{}".to_string()),
    )?;

    let config = serde_json::json!({
        "branding": {
            "name": "api_basement",
            "primary_color": "#0ea5e9",
            "logo_path": "assets/logo.svg"
        },
        "custom_css_path": "styles/custom.css",
        "schema_paths": ["schemas/object.schema.json"],
        "storage_dir": ".cloud-shell/storage",
        "custom_endpoints": [],
        "app_packs": [],
        "compatibility_routes": [],
        "cors_origins": [
            "http://localhost:3000",
            "http://127.0.0.1:3000",
            "http://localhost:5173",
            "http://127.0.0.1:5173",
            "tauri://localhost",
            "http://tauri.localhost"
        ],
        "tunnel": {
            "mode": "lan",
            "domain": "localhost",
            "subdomain": "api-basement"
        }
    });

    fs::write(
        config_path,
        serde_json::to_string_pretty(&config).unwrap_or_else(|_| "{}".to_string()),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_config_creates_first_run_defaults() {
        let tempdir = tempdir().expect("tempdir should create");
        let config_path = tempdir.path().join("cloud.config.json");

        let config = AppConfig::load(&config_path).expect("default config should load");

        assert_eq!(config.branding.name, "api_basement");
        assert_eq!(config.schema_paths.len(), 1);
        assert!(config_path.exists());
        assert!(tempdir.path().join("schemas/object.schema.json").exists());
    }

    #[test]
    fn invalid_json_returns_parse_error() {
        let tempdir = tempdir().expect("tempdir should create");
        let config_path = tempdir.path().join("cloud.config.json");
        fs::write(&config_path, "{not json").unwrap();

        let error = AppConfig::load(&config_path).expect_err("invalid JSON should fail");
        assert!(matches!(error, ConfigError::ParseConfig { path, .. } if path == config_path));
    }

    #[test]
    fn missing_required_fields_return_parse_error() {
        let tempdir = tempdir().expect("tempdir should create");
        let config_path = tempdir.path().join("cloud.config.json");
        fs::write(&config_path, r#"{"branding":{"name":"Missing fields"}}"#).unwrap();

        let error = AppConfig::load(&config_path).expect_err("missing fields should fail");
        assert!(matches!(error, ConfigError::ParseConfig { .. }));
    }

    #[test]
    fn read_from_directory_returns_read_error() {
        let tempdir = tempdir().expect("tempdir should create");
        let error = AppConfig::load(tempdir.path()).expect_err("directory read should fail");
        assert!(matches!(
            error,
            ConfigError::ReadConfig { path, .. } if path == tempdir.path()
        ));
    }

    #[test]
    fn default_values_and_tunnel_urls_are_available() {
        let tempdir = tempdir().expect("tempdir should create");
        let config_path = tempdir.path().join("cloud.config.json");
        let config = AppConfig::load(&config_path).expect("defaults should load");

        assert_eq!(config.tunnel_domain(), "localhost");
        assert_eq!(config.tunnel_subdomain(), "api-basement");
        assert_eq!(
            config.cors_origins,
            vec![
                "http://localhost:3000",
                "http://127.0.0.1:3000",
                "http://localhost:5173",
                "http://127.0.0.1:5173",
                "tauri://localhost",
                "http://tauri.localhost",
            ]
        );
        assert_eq!(config.tunnel.mode.as_deref(), Some("lan"));
        assert_eq!(
            config.storage_dir.as_deref(),
            Some(std::path::Path::new(".cloud-shell/storage"))
        );

        let config = AppConfig {
            tunnel: Default::default(),
            ..config
        };
        assert_eq!(config.tunnel_domain(), "cloud-shell.dev");
        assert_eq!(config.tunnel_subdomain(), "local");
    }

    #[test]
    fn default_workspace_write_failure_returns_read_error() {
        let tempdir = tempdir().expect("tempdir should create");
        let blocked_parent = tempdir.path().join("not-a-directory");
        fs::write(&blocked_parent, "file").unwrap();
        let config_path = blocked_parent.join("cloud.config.json");

        let error = AppConfig::load(&config_path).expect_err("workspace creation should fail");
        assert!(matches!(
            error,
            ConfigError::ReadConfig { path, .. } if path == config_path
        ));
    }
}

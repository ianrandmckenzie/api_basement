use std::path::{Path, PathBuf};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use api_basement::config::AppConfig;
use api_basement::tunnel::{TunnelHandle, TunnelBackendSelection, TunnelConfig};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct DashboardSnapshot {
    pub brand_name: String,
    pub primary_color: String,
    pub custom_css: String,
    pub cpu_usage: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    pub storage_status: String,
    pub tunnel_status: String,
    pub tunnel_url: Option<String>,
    pub tunnel_backend: String,
    pub tunnel_details: String,
    pub daemon_status: String,
    pub explorer_status: String,
}

#[derive(Clone)]
pub struct DashboardState {
    custom_css_path: PathBuf,
    snapshot: std::sync::Arc<std::sync::Mutex<DashboardSnapshot>>,
}

impl DashboardState {
    pub fn new(brand_name: String, primary_color: String, custom_css_path: PathBuf, custom_css: String) -> Self {
        Self {
            custom_css_path,
            snapshot: std::sync::Arc::new(std::sync::Mutex::new(DashboardSnapshot {
                brand_name,
                primary_color,
                custom_css,
                cpu_usage: 0.0,
                memory_used: 0,
                memory_total: 0,
                disk_used: 0,
                disk_total: 0,
                storage_status: "starting".to_string(),
                tunnel_status: "starting".to_string(),
                tunnel_url: None,
                tunnel_backend: "mock".to_string(),
                tunnel_details: "waiting for tunnel backend".to_string(),
                daemon_status: "starting".to_string(),
                explorer_status: "starting".to_string(),
            })),
        }
    }

    pub fn snapshot(&self) -> DashboardSnapshot {
        let mut snapshot = self
            .snapshot
            .lock()
            .expect("dashboard state should lock")
            .clone();

        if let Ok(custom_css) = std::fs::read_to_string(&self.custom_css_path) {
            snapshot.custom_css = custom_css;
        }

        snapshot
    }

    pub fn update<F>(&self, update: F)
    where
        F: FnOnce(&mut DashboardSnapshot),
    {
        let mut guard = self.snapshot.lock().expect("dashboard state should lock");
        update(&mut guard);
    }
}

#[derive(Clone)]
pub struct TunnelRuntimeState {
    handle: Arc<Mutex<Option<TunnelHandle>>>,
    bind: SocketAddr,
}

impl TunnelRuntimeState {
    pub fn new(bind: SocketAddr) -> Self {
        Self {
            handle: Arc::new(Mutex::new(None)),
            bind,
        }
    }

    pub async fn replace(
        &self,
        config: &AppConfig,
    ) -> tokio::sync::watch::Receiver<Option<api_basement::tunnel::TunnelStatus>> {
        let old_handle = self.handle.lock()
            .expect("tunnel runtime should lock")
            .take();
        if let Some(handle) = old_handle {
            handle.shutdown().await;
        }

        let handle = api_basement::tunnel::spawn(
            TunnelBackendSelection::from_config(config),
            TunnelConfig::from_bind(
                self.bind,
                config.tunnel_domain(),
                config.tunnel_subdomain(),
            ),
        );
        let updates = handle.subscribe();
        *self.handle.lock().expect("tunnel runtime should lock") = Some(handle);
        updates
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SettingsSnapshot {
    pub enabled: bool,
    pub custom_css_path: String,
    pub cloud_config_path: String,
    pub schema_paths: Vec<String>,
    pub onboarding_required: bool,
}

#[derive(Clone)]
pub struct SettingsState {
    project_root: PathBuf,
    snapshot: std::sync::Arc<std::sync::Mutex<SettingsSnapshot>>,
}

impl SettingsState {
    pub fn new(project_root: PathBuf, config: &AppConfig, onboarding_required: bool) -> Self {
        let snapshot = SettingsSnapshot {
            enabled: environment_is_development(&project_root),
            custom_css_path: config.custom_css_path.to_string_lossy().to_string(),
            cloud_config_path: "cloud.config.json".to_string(),
            schema_paths: config
                .schema_paths
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect(),
            onboarding_required,
        };

        Self {
            project_root,
            snapshot: std::sync::Arc::new(std::sync::Mutex::new(snapshot)),
        }
    }

    pub fn snapshot(&self) -> SettingsSnapshot {
        self.snapshot
            .lock()
            .expect("settings state should lock")
            .clone()
    }

    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    pub fn update_schema_paths(&self, schema_paths: Vec<String>) {
        let mut guard = self.snapshot.lock().expect("settings state should lock");
        guard.schema_paths = schema_paths;
    }

    pub fn complete_onboarding(&self) {
        let mut guard = self.snapshot.lock().expect("settings state should lock");
        guard.onboarding_required = false;
    }
}

fn environment_is_development(project_root: &Path) -> bool {
    let env_path = project_root.join(".env");
    let contents = match std::fs::read_to_string(env_path) {
        Ok(contents) => contents,
        Err(_) => return false,
    };

    contents.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return false;
        }

        match trimmed.split_once('=') {
            Some((key, value)) if key.trim() == "ENVIRONMENT" => {
                value
                    .trim()
                    .trim_matches(|quote| quote == '"' || quote == '\'')
                    .eq_ignore_ascii_case("development")
            }
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use api_basement::config::{Branding, TunnelSettings};
    use tempfile::tempdir;

    fn test_config() -> AppConfig {
        AppConfig {
            branding: Branding {
                name: "Test App".to_string(),
                primary_color: "#123456".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![
                "schemas/notes.schema.json".into(),
                "schemas/tasks.schema.json".into(),
            ],
            storage_dir: None,
            custom_endpoints: Vec::new(),
            tunnel: TunnelSettings {
                mode: Some("mock".to_string()),
                domain: Some("example.com".to_string()),
                subdomain: Some("test".to_string()),
                ..Default::default()
            },
            cors_origins: Vec::new(),
            app_packs: Vec::new(),
            compatibility_routes: Vec::new(),
        }
    }

    #[test]
    fn dashboard_state_starts_with_defaults_and_applies_updates() {
        let tempdir = tempdir().unwrap();
        let state = DashboardState::new(
            "Test App".to_string(),
            "#123456".to_string(),
            tempdir.path().join("missing.css"),
            ":root { color: red; }".to_string(),
        );

        let initial = state.snapshot();
        assert_eq!(initial.brand_name, "Test App");
        assert_eq!(initial.primary_color, "#123456");
        assert_eq!(initial.custom_css, ":root { color: red; }");
        assert_eq!(initial.cpu_usage, 0.0);
        assert_eq!(initial.storage_status, "starting");
        assert_eq!(initial.tunnel_backend, "mock");

        state.update(|snapshot| {
            snapshot.daemon_status = "running".to_string();
            snapshot.cpu_usage = 12.5;
            snapshot.tunnel_url = Some("https://test.example.com".to_string());
        });

        let updated = state.snapshot();
        assert_eq!(updated.daemon_status, "running");
        assert_eq!(updated.cpu_usage, 12.5);
        assert_eq!(
            updated.tunnel_url.as_deref(),
            Some("https://test.example.com")
        );
    }

    #[test]
    fn dashboard_snapshot_refreshes_custom_css_from_disk() {
        let tempdir = tempdir().unwrap();
        let css_path = tempdir.path().join("custom.css");
        std::fs::write(&css_path, ":root { color: blue; }").unwrap();
        let state = DashboardState::new(
            "Test App".to_string(),
            "#123456".to_string(),
            css_path,
            "fallback".to_string(),
        );

        assert_eq!(state.snapshot().custom_css, ":root { color: blue; }");
    }

    #[test]
    fn settings_state_builds_updates_and_completes_onboarding() {
        let tempdir = tempdir().unwrap();
        std::fs::write(tempdir.path().join(".env"), "ENVIRONMENT=development\n").unwrap();
        let state = SettingsState::new(tempdir.path().to_path_buf(), &test_config(), true);

        let initial = state.snapshot();
        assert!(initial.enabled);
        assert!(initial.onboarding_required);
        assert_eq!(initial.custom_css_path, "styles/custom.css");
        assert_eq!(initial.cloud_config_path, "cloud.config.json");
        assert_eq!(
            initial.schema_paths,
            vec!["schemas/notes.schema.json", "schemas/tasks.schema.json"]
        );
        assert_eq!(state.project_root(), tempdir.path());

        state.update_schema_paths(vec!["schemas/items.schema.json".to_string()]);
        state.complete_onboarding();

        let updated = state.snapshot();
        assert_eq!(updated.schema_paths, vec!["schemas/items.schema.json"]);
        assert!(!updated.onboarding_required);
    }

    #[test]
    fn development_environment_accepts_supported_env_syntax() {
        let tempdir = tempdir().unwrap();
        let cases = [
            "ENVIRONMENT=development",
            "  ENVIRONMENT = \"DEVELOPMENT\"  ",
            "# ignored\nOTHER=value\nENVIRONMENT='development'",
        ];

        for contents in cases {
            std::fs::write(tempdir.path().join(".env"), contents).unwrap();
            assert!(
                environment_is_development(tempdir.path()),
                "expected development for {contents:?}"
            );
        }
    }

    #[test]
    fn development_environment_rejects_missing_or_non_development_values() {
        let tempdir = tempdir().unwrap();
        assert!(!environment_is_development(tempdir.path()));

        for contents in [
            "",
            "# ENVIRONMENT=development",
            "ENVIRONMENT=production",
            "APP_ENVIRONMENT=development",
            "ENVIRONMENT",
        ] {
            std::fs::write(tempdir.path().join(".env"), contents).unwrap();
            assert!(
                !environment_is_development(tempdir.path()),
                "expected non-development for {contents:?}"
            );
        }
    }

    #[tokio::test]
    async fn tunnel_runtime_replaces_existing_handle() {
        let runtime = TunnelRuntimeState::new("127.0.0.1:3010".parse().unwrap());
        let config = test_config();

        let mut first = runtime.replace(&config).await;
        tokio::time::timeout(std::time::Duration::from_secs(1), first.changed())
            .await
            .expect("first tunnel status should arrive")
            .expect("first tunnel status channel should remain open");
        assert_eq!(
            first
                .borrow()
                .as_ref()
                .expect("first status should be present")
                .backend_label,
            "mock"
        );

        let mut second = runtime.replace(&config).await;
        tokio::time::timeout(std::time::Duration::from_secs(1), second.changed())
            .await
            .expect("replacement tunnel status should arrive")
            .expect("replacement tunnel status channel should remain open");
        assert_eq!(
            second
                .borrow()
                .as_ref()
                .expect("replacement status should be present")
                .state,
            "connected"
        );
        assert!(first.has_changed().is_err());
    }
}

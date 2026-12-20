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
                value.trim().trim_matches('"').eq_ignore_ascii_case("development")
            }
            _ => false,
        }
    })
}

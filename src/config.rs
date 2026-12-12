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
    pub custom_endpoints: Vec<CustomEndpoint>,
    #[serde(default)]
    pub tunnel: TunnelSettings,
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TunnelSettings {
    pub domain: Option<String>,
    pub subdomain: Option<String>,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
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

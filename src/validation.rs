use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::config::AppConfig;

#[derive(Debug, Error)]
pub enum ValidationError {
    #[error("missing referenced asset: {path}")]
    MissingAsset { path: PathBuf },
}

pub fn validate_config(
    config: &AppConfig,
    config_dir: Option<&Path>,
) -> Result<(), ValidationError> {
    validate_path(&resolve(config_dir, &config.branding.logo_path))?;
    validate_path(&resolve(config_dir, &config.custom_css_path))?;

    for schema_path in &config.schema_paths {
        validate_path(&resolve(config_dir, schema_path))?;
    }

    Ok(())
}

fn resolve(config_dir: Option<&Path>, path: &Path) -> PathBuf {
    match config_dir {
        Some(base) if path.is_relative() => base.join(path),
        _ => path.to_path_buf(),
    }
}

fn validate_path(path: &Path) -> Result<(), ValidationError> {
    if path.exists() {
        Ok(())
    } else {
        Err(ValidationError::MissingAsset {
            path: path.to_path_buf(),
        })
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Branding, CustomEndpoint, TunnelSettings};
    use tempfile::tempdir;

    fn config(logo: &Path, css: &Path, schemas: Vec<PathBuf>) -> AppConfig {
        AppConfig {
            branding: Branding {
                name: "Test".to_string(),
                primary_color: "#000000".to_string(),
                logo_path: logo.to_path_buf(),
            },
            custom_css_path: css.to_path_buf(),
            schema_paths: schemas,
            storage_dir: None,
            custom_endpoints: vec![CustomEndpoint {
                method: "GET".to_string(),
                path: "/api/v1/items".to_string(),
                sql_query: "SELECT 1".to_string(),
            }],
            cors_origins: vec![],
            tunnel: TunnelSettings::default(),
            app_packs: vec![],
            compatibility_routes: vec![],
        }
    }

    #[test]
    fn valid_relative_paths_resolve_from_config_directory() {
        let tempdir = tempdir().expect("tempdir should create");
        std::fs::create_dir_all(tempdir.path().join("assets")).unwrap();
        std::fs::create_dir_all(tempdir.path().join("styles")).unwrap();
        std::fs::create_dir_all(tempdir.path().join("schemas")).unwrap();
        std::fs::write(tempdir.path().join("assets/logo.svg"), "<svg></svg>").unwrap();
        std::fs::write(tempdir.path().join("styles/custom.css"), "body {}").unwrap();
        std::fs::write(tempdir.path().join("schemas/objects.schema.json"), "{}").unwrap();

        let config = config(
            Path::new("assets/logo.svg"),
            Path::new("styles/custom.css"),
            vec![PathBuf::from("schemas/objects.schema.json")],
        );

        validate_config(&config, Some(tempdir.path()))
            .expect("relative assets should resolve and validate");
    }

    #[test]
    fn absolute_paths_validate_without_config_directory_resolution() {
        let tempdir = tempdir().expect("tempdir should create");
        let logo = tempdir.path().join("logo.svg");
        let css = tempdir.path().join("custom.css");
        let schema = tempdir.path().join("objects.schema.json");
        std::fs::write(&logo, "<svg></svg>").unwrap();
        std::fs::write(&css, "body {}").unwrap();
        std::fs::write(&schema, "{}").unwrap();

        let config = config(&logo, &css, vec![schema]);

        validate_config(&config, Some(Path::new("/unrelated/config-directory")))
            .expect("absolute assets should validate");
    }

    #[test]
    fn missing_logo_css_schema_and_directory_are_reported() {
        let tempdir = tempdir().expect("tempdir should create");

        let logo = config(
            Path::new("missing-logo.svg"),
            Path::new("missing.css"),
            vec![PathBuf::from("missing-directory/missing.schema.json")],
        );
        let error =
            validate_config(&logo, Some(tempdir.path())).expect_err("logo should fail first");
        assert!(matches!(
            error,
            ValidationError::MissingAsset { path }
                if path == tempdir.path().join("missing-logo.svg")
        ));

        let css = config(
            Path::new("logo.svg"),
            Path::new("missing.css"),
            vec![PathBuf::from("missing.schema.json")],
        );
        std::fs::write(tempdir.path().join("logo.svg"), "<svg></svg>").unwrap();
        let error = validate_config(&css, Some(tempdir.path())).expect_err("css should fail");
        assert!(matches!(
            error,
            ValidationError::MissingAsset { path }
                if path == tempdir.path().join("missing.css")
        ));

        let schema = config(
            Path::new("logo.svg"),
            Path::new("custom.css"),
            vec![PathBuf::from("missing-directory/missing.schema.json")],
        );
        std::fs::write(tempdir.path().join("custom.css"), "body {}").unwrap();
        let error = validate_config(&schema, Some(tempdir.path())).expect_err("schema should fail");
        assert!(matches!(
            error,
            ValidationError::MissingAsset { path }
                if path == tempdir.path().join("missing-directory/missing.schema.json")
        ));
    }

    #[test]
    fn empty_schema_list_is_valid() {
        let tempdir = tempdir().expect("tempdir should create");
        std::fs::write(tempdir.path().join("logo.svg"), "<svg></svg>").unwrap();
        std::fs::write(tempdir.path().join("custom.css"), "body {}").unwrap();
        let config = config(Path::new("logo.svg"), Path::new("custom.css"), vec![]);

        validate_config(&config, Some(tempdir.path())).expect("no schemas should be valid");
    }

    #[test]
    fn resolve_handles_absolute_and_relative_paths() {
        assert_eq!(
            resolve(None, Path::new("relative.json")),
            PathBuf::from("relative.json")
        );
        assert_eq!(
            resolve(Some(Path::new("/config")), Path::new("relative.json")),
            PathBuf::from("/config/relative.json")
        );
        assert_eq!(
            resolve(
                Some(Path::new("/config")),
                Path::new("/absolute/schema.json")
            ),
            PathBuf::from("/absolute/schema.json")
        );
    }

    #[test]
    fn validate_path_accepts_directories_and_existing_files() {
        let tempdir = tempdir().expect("tempdir should create");
        validate_path(tempdir.path()).expect("existing directory should validate");

        let file = tempdir.path().join("asset");
        std::fs::write(&file, "data").unwrap();
        validate_path(&file).expect("existing file should validate");
    }
}

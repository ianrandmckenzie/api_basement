use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AppPack {
    pub id: String,
    pub name: String,
    pub description: String,
    pub collections: Vec<AppPackCollection>,
    #[serde(default)]
    pub compatibility_routes: Vec<CompatibilityRoute>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AppPackCollection {
    pub name: String,
    pub schema: Value,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CompatibilityRoute {
    pub alias: String,
    pub collection: String,
}

#[derive(Debug, Error)]
pub enum AppPackError {
    #[error("failed to read app packs directory '{path}': {source}")]
    ReadDirectory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to read app pack '{path}': {source}")]
    ReadFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse app pack '{path}': {source}")]
    ParseFile {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("unknown app pack '{id}'")]
    UnknownPack { id: String },
}

pub fn app_packs_dir(project_root: &Path) -> PathBuf {
    project_root.join("app_packs")
}

pub fn list_app_packs(folder: &Path) -> Result<Vec<AppPack>, AppPackError> {
    if !folder.exists() {
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(folder).map_err(|source| AppPackError::ReadDirectory {
        path: folder.to_path_buf(),
        source,
    })?;

    let mut packs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| AppPackError::ReadDirectory {
            path: folder.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        packs.push(read_app_pack_file(&path)?);
    }

    packs.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(packs)
}

pub fn app_pack(folder: &Path, id: &str) -> Result<Option<AppPack>, AppPackError> {
    for pack in list_app_packs(folder)? {
        if pack.id == id {
            return Ok(Some(pack));
        }
    }
    Ok(None)
}

fn read_app_pack_file(path: &Path) -> Result<AppPack, AppPackError> {
    let contents = fs::read_to_string(path).map_err(|source| AppPackError::ReadFile {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&contents).map_err(|source| AppPackError::ParseFile {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    fn write_pack(folder: &Path, file_name: &str, pack: Value) {
        fs::create_dir_all(folder).unwrap();
        fs::write(
            folder.join(file_name),
            serde_json::to_string_pretty(&pack).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn app_pack_catalog_discovers_json_files_and_sorts_them() {
        let tempdir = tempdir().unwrap();
        let folder = tempdir.path().join("app_packs");
        write_pack(
            &folder,
            "zeta.json",
            json!({
                "id": "zeta",
                "name": "Zeta",
                "description": "Second pack",
                "collections": [],
                "compatibility_routes": []
            }),
        );
        write_pack(
            &folder,
            "alpha.json",
            json!({
                "id": "alpha",
                "name": "Alpha",
                "description": "First pack",
                "collections": [],
                "compatibility_routes": []
            }),
        );

        let packs = list_app_packs(&folder).unwrap();
        assert_eq!(
            packs
                .iter()
                .map(|pack| pack.id.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "zeta"]
        );
        assert_eq!(app_pack(&folder, "zeta").unwrap().unwrap().name, "Zeta");
        assert!(app_pack(&folder, "missing").unwrap().is_none());
    }

    #[test]
    fn app_pack_catalog_returns_empty_for_missing_folder() {
        let tempdir = tempdir().unwrap();
        assert!(list_app_packs(&tempdir.path().join("missing"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn app_pack_json_builds_collections_and_routes() {
        let tempdir = tempdir().unwrap();
        let folder = tempdir.path().join("app_packs");
        write_pack(
            &folder,
            "example.json",
            json!({
                "id": "example",
                "name": "Example",
                "description": "A generic example",
                "collections": [{
                    "name": "items",
                    "schema": {
                        "$schema": "https://json-schema.org/draft/2020-12/schema",
                        "title": "Items",
                        "type": "object",
                        "properties": {
                            "name": {"type": "string"}
                        },
                        "required": ["name"],
                        "additionalProperties": true,
                        "x-file-upload": false
                    }
                }],
                "compatibility_routes": [{
                    "alias": "item-list",
                    "collection": "items"
                }]
            }),
        );

        let pack = app_pack(&folder, "example").unwrap().unwrap();
        assert_eq!(pack.collections[0].name, "items");
        assert_eq!(pack.compatibility_routes[0].alias, "item-list");
        assert_eq!(pack.compatibility_routes[0].collection, "items");
    }

    #[test]
    fn repository_app_pack_folder_loads_declared_packs() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("app_packs");
        let packs = list_app_packs(&folder).unwrap();

        assert!(!packs.is_empty());
        for pack in packs {
            assert!(!pack.id.is_empty());
            assert!(!pack.name.is_empty());
            assert!(!pack.collections.is_empty());
        }
    }

    #[test]
    fn app_pack_catalog_ignores_non_json_files() {
        let tempdir = tempdir().unwrap();
        let folder = tempdir.path().join("app_packs");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("README.md"), "not a pack").unwrap();
        write_pack(
            &folder,
            "valid.json",
            json!({
                "id": "valid",
                "name": "Valid",
                "description": "A valid pack",
                "collections": []
            }),
        );

        let packs = list_app_packs(&folder).unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].id, "valid");
        assert!(packs[0].compatibility_routes.is_empty());
    }

    #[test]
    fn app_pack_catalog_reports_invalid_json_with_its_path() {
        let tempdir = tempdir().unwrap();
        let folder = tempdir.path().join("app_packs");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("broken.json");
        fs::write(&path, "{not valid json").unwrap();

        let error = list_app_packs(&folder).unwrap_err();
        match error {
            AppPackError::ParseFile {
                path: error_path, ..
            } => assert_eq!(error_path, path),
            other => panic!("expected parse error, got {other:?}"),
        }
    }

    #[test]
    fn app_pack_catalog_reports_missing_required_fields() {
        let tempdir = tempdir().unwrap();
        let folder = tempdir.path().join("app_packs");
        write_pack(
            &folder,
            "incomplete.json",
            json!({"id": "incomplete", "name": "Incomplete"}),
        );

        assert!(matches!(
            list_app_packs(&folder),
            Err(AppPackError::ParseFile { .. })
        ));
    }
}

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use api_basement::config::AppConfig;
use api_basement::storage::StorageEngine;

#[derive(Clone, Debug, Serialize)]
pub struct ExplorerRow {
    pub values: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExplorerSnapshot {
    pub schema_name: String,
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<ExplorerRow>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExplorerCatalogSnapshot {
    pub active_table: String,
    pub tables: Vec<ExplorerSnapshot>,
}

#[derive(Clone)]
pub struct ExplorerState {
    storage: StorageEngine,
    snapshot: Arc<RwLock<ExplorerCatalogSnapshot>>,
}

impl ExplorerState {
    pub async fn initialize(
        config: AppConfig,
        config_dir: PathBuf,
    ) -> Result<Self, std::io::Error> {
        let explorer_dir = config_dir.join(".cloud-shell");
        std::fs::create_dir_all(&explorer_dir)?;
        let db_path = explorer_dir.join("state.db");

        let connect_options = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(connect_options)
            .await
            .map_err(io_error)?;

        let mut schemas = HashMap::new();
        let mut tables = Vec::new();

        for schema_path in &config.schema_paths {
            let schema_file = resolve_path(&config_dir, schema_path);
            let schema_name = schema_table_name(&schema_file);
            let schema_json = std::fs::read_to_string(&schema_file)?;
            let mut schema_value: serde_json::Value = serde_json::from_str(&schema_json)?;
            if let serde_json::Value::Object(map) = &mut schema_value {
                map.entry("x-file-upload".to_string())
                    .or_insert(serde_json::Value::Bool(true));
            }
            let collection_schema =
                StorageEngine::collection_schema_from_value(schema_value.clone())
                    .map_err(io_error)?;
            schemas.insert(schema_name.clone(), collection_schema);

            let title = schema_value
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(schema_name.as_str())
                .to_string();

            let columns = schema_value
                .get("properties")
                .and_then(serde_json::Value::as_object)
                .map(|properties| properties.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_else(|| vec!["id".to_string(), "name".to_string()]);
            tables.push(ExplorerSnapshot {
                schema_name: schema_name.clone(),
                title,
                columns,
                rows: Vec::new(),
            });
        }

        let storage_dir = config_dir.join(".cloud-shell/storage");
        let storage = StorageEngine::new(pool, schemas, storage_dir)
            .await
            .map_err(io_error)?;
        let mut initialized_tables = Vec::new();
        for table in &tables {
            let snapshot = build_storage_snapshot(&storage, table).await.map_err(io_error)?;
            initialized_tables.push(snapshot);
        }
        tables = initialized_tables;

        let active_table = tables
            .first()
            .map(|table| table.schema_name.clone())
            .unwrap_or_else(|| "objects".to_string());

        let snapshot = ExplorerCatalogSnapshot {
            active_table,
            tables,
        };

        Ok(Self {
            storage,
            snapshot: Arc::new(RwLock::new(snapshot)),
        })
    }

    pub fn storage(&self) -> StorageEngine {
        self.storage.clone()
    }

    pub async fn reload_collection(
        &self,
        config_dir: &Path,
        relative_path: &str,
    ) -> Result<(), String> {
        let schema_file = resolve_path(config_dir, Path::new(relative_path));
        let schema_name = schema_table_name(&schema_file);
        let schema_json = std::fs::read_to_string(&schema_file).map_err(|error| error.to_string())?;
        let mut schema_value: serde_json::Value =
            serde_json::from_str(&schema_json).map_err(|error| error.to_string())?;
        if let serde_json::Value::Object(map) = &mut schema_value {
            map.entry("x-file-upload".to_string())
                .or_insert(serde_json::Value::Bool(true));
        }
        self.storage
            .add_collection_schema(&schema_name, schema_value.clone())
            .await
            .map_err(|error| error.to_string())?;

        let title = schema_value
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(schema_name.as_str())
            .to_string();
        let columns = schema_value
            .get("properties")
            .and_then(serde_json::Value::as_object)
            .map(|properties| properties.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_else(|| vec!["id".to_string(), "name".to_string()]);
        let table = ExplorerSnapshot {
            schema_name: schema_name.clone(),
            title,
            columns,
            rows: Vec::new(),
        };
        let refreshed = build_storage_snapshot(&self.storage, &table)
            .await
            .map_err(|error| error.to_string())?;

        let mut catalog = self.snapshot.write().expect("explorer snapshot should lock");
        if let Some(existing) = catalog
            .tables
            .iter_mut()
            .find(|existing| existing.schema_name == schema_name)
        {
            *existing = refreshed;
        } else {
            catalog.tables.push(refreshed);
        }
        catalog.active_table = schema_name;
        Ok(())
    }

    pub async fn snapshot(&self) -> ExplorerCatalogSnapshot {
        let mut tables = Vec::new();
        let catalog = self.snapshot.read().expect("explorer snapshot should lock").clone();

        for table in &catalog.tables {
            let refreshed = build_storage_snapshot(&self.storage, table)
                .await
                .expect("explorer snapshot should be queryable");

            tables.push(refreshed);
        }

        ExplorerCatalogSnapshot {
            active_table: catalog.active_table.clone(),
            tables,
        }
    }

    pub async fn create_record(
        &self,
        table_name: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let mut values = values.clone();
        if values.get("id").map(|value| value.trim().is_empty()).unwrap_or(true) {
            values.remove("id");
        }
        let metadata = serde_json::Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), serde_json::Value::String(value.clone())))
                .collect::<serde_json::Map<_, _>>(),
        );
        self.storage
            .create_json_record(table_name, metadata)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn update_record(
        &self,
        table_name: &str,
        original_id: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let mut values = values.clone();
        if !values.contains_key("id") || values.get("id").map(|value| value.trim().is_empty()).unwrap_or(true) {
            values.insert("id".to_string(), original_id.to_string());
        }
        let metadata = serde_json::Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), serde_json::Value::String(value.clone())))
                .collect::<serde_json::Map<_, _>>(),
        );
        self.storage
            .update_json_record(table_name, original_id, metadata)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "record not found".to_string())?;
        Ok(())
    }

    pub async fn delete_record(&self, table_name: &str, id: &str) -> Result<(), String> {
        self.storage
            .delete_json_record(table_name, id)
            .await
            .map_err(|error| error.to_string())?
            .then_some(())
            .ok_or_else(|| "record not found".to_string())?;
        Ok(())
    }

}

async fn build_storage_snapshot(
    storage: &StorageEngine,
    table: &ExplorerSnapshot,
) -> Result<ExplorerSnapshot, api_basement::storage::StorageError> {
    let records = storage.list_records(&table.schema_name).await?;
    let mut rows = Vec::new();
    let mut columns = table.columns.clone();

    for record in records {
        let mut values = BTreeMap::new();
        if let serde_json::Value::Object(object) = record {
            for (key, value) in object {
                if !columns.iter().any(|column| column == &key) {
                    columns.push(key.clone());
                }
                values.insert(
                    key,
                    match value {
                        serde_json::Value::String(text) => text,
                        serde_json::Value::Null => String::new(),
                        other => other.to_string(),
                    },
                );
            }
        }
        rows.push(ExplorerRow { values });
    }

    Ok(ExplorerSnapshot {
        schema_name: table.schema_name.clone(),
        title: table.title.clone(),
        columns,
        rows,
    })
}

fn schema_table_name(schema_file: &Path) -> String {
    schema_file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("objects")
        .replace(".schema", "")
        .replace('-', "_")
}

fn resolve_path(base: &Path, path: &Path) -> PathBuf {
    if path.is_relative() {
        base.join(path)
    } else {
        path.to_path_buf()
    }
}

fn io_error(error: impl std::error::Error + Send + Sync + 'static) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Other, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn reload_collection_adds_generated_table_and_selects_it() {
        let tempdir = tempdir().unwrap();
        let root = tempdir.path();
        std::fs::create_dir_all(root.join("schemas")).unwrap();
        let config_path = root.join("cloud.config.json");
        std::fs::write(
            root.join("schemas/generated.schema.json"),
            r#"{"title":"Generated","type":"object","properties":{"id":{"type":"string"},"name":{"type":"string"}},"required":["name"],"additionalProperties":true}"#,
        )
        .unwrap();
        std::fs::write(
            &config_path,
            serde_json::to_string_pretty(&serde_json::json!({
                "branding":{"name":"Test","primary_color":"#0ea5e9","logo_path":"assets/logo.svg"},
                "custom_css_path":"styles/custom.css",
                "schema_paths":["schemas/generated.schema.json"],
                "custom_endpoints":[],"tunnel":{},"cors_origins":[],"app_packs":[],"compatibility_routes":[]
            }))
            .unwrap(),
        )
        .unwrap();
        let config = AppConfig::load(&config_path).unwrap();
        let explorer = ExplorerState::initialize(config, root.to_path_buf())
            .await
            .unwrap();

        let snapshot = explorer.snapshot().await;
        assert_eq!(snapshot.active_table, "generated");
        assert!(snapshot
            .tables
            .iter()
            .any(|table| table.schema_name == "generated"));

        explorer
            .reload_collection(root, "schemas/generated.schema.json")
            .await
            .unwrap();
        let reloaded = explorer.snapshot().await;
        assert_eq!(reloaded.active_table, "generated");
    }
}

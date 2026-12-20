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
    use api_basement::config::{Branding, TunnelSettings};
    use serde_json::json;
    use tempfile::tempdir;
    use tokio::io::empty;

    fn config(schema_paths: Vec<PathBuf>) -> AppConfig {
        AppConfig {
            branding: Branding {
                name: "Test".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths,
            storage_dir: None,
            custom_endpoints: Vec::new(),
            tunnel: TunnelSettings::default(),
            cors_origins: Vec::new(),
            app_packs: Vec::new(),
            compatibility_routes: Vec::new(),
        }
    }

    fn write_schema(root: &Path, name: &str, schema: serde_json::Value) -> PathBuf {
        let schemas = root.join("schemas");
        std::fs::create_dir_all(&schemas).unwrap();
        let path = schemas.join(format!("{name}.schema.json"));
        std::fs::write(&path, serde_json::to_string_pretty(&schema).unwrap()).unwrap();
        path
    }

    fn item_schema(title: &str, file_upload: bool) -> serde_json::Value {
        json!({
            "title": title,
            "type": "object",
            "properties": {
                "id": {"type": "string"},
                "name": {"type": "string"},
                "details": {"type": "string"}
            },
            "required": ["name"],
            "additionalProperties": false,
            "x-file-upload": file_upload
        })
    }

    fn values(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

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

    #[tokio::test]
    async fn initialize_loads_relative_and_absolute_schemas() {
        let tempdir = tempdir().unwrap();
        let root = tempdir.path();
        let relative = write_schema(root, "notes", item_schema("Notes", false));
        let absolute = write_schema(root, "tasks", item_schema("Tasks", true));
        assert_eq!(relative, root.join("schemas/notes.schema.json"));

        let explorer = ExplorerState::initialize(
            config(vec![
                PathBuf::from("schemas/notes.schema.json"),
                absolute,
            ]),
            root.to_path_buf(),
        )
        .await
        .unwrap();
        let snapshot = explorer.snapshot().await;

        assert_eq!(snapshot.active_table, "notes");
        assert_eq!(snapshot.tables.len(), 2);
        assert_eq!(snapshot.tables[0].title, "Notes");
        assert_eq!(
            snapshot.tables[0].columns,
            vec!["details", "id", "name"]
        );
        assert_eq!(snapshot.tables[1].schema_name, "tasks");
        assert!(root.join(".cloud-shell/state.db").exists());
    }

    #[tokio::test]
    async fn initialize_supports_an_empty_workspace() {
        let tempdir = tempdir().unwrap();
        let explorer = ExplorerState::initialize(config(Vec::new()), tempdir.path().to_path_buf())
            .await
            .unwrap();

        let snapshot = explorer.snapshot().await;
        assert_eq!(snapshot.active_table, "objects");
        assert!(snapshot.tables.is_empty());
        assert!(tempdir.path().join(".cloud-shell/state.db").exists());
    }

    #[tokio::test]
    async fn initialize_reports_missing_schema_files() {
        let tempdir = tempdir().unwrap();
        let error = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/missing.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .err()
        .expect("missing schema should fail");

        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn initialize_reports_invalid_json_and_invalid_schemas() {
        let tempdir = tempdir().unwrap();
        std::fs::create_dir_all(tempdir.path().join("schemas")).unwrap();
        let invalid_json = tempdir.path().join("schemas/broken.schema.json");
        std::fs::write(&invalid_json, "{not json").unwrap();

        let error = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/broken.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .err()
        .expect("invalid JSON should fail");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);

        write_schema(tempdir.path(), "invalid", json!({"type": 12}));
        let error = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/invalid.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .err()
        .expect("invalid JSON Schema should fail");
        assert!(error.to_string().contains("failed to compile schema"));
    }

    #[tokio::test]
    async fn explorer_creates_updates_and_deletes_records() {
        let tempdir = tempdir().unwrap();
        write_schema(tempdir.path(), "items", item_schema("Items", false));
        let explorer = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/items.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .unwrap();

        explorer
            .create_record(
                "items",
                &values(&[("id", "  "), ("name", "First"), ("details", "Initial")]),
            )
            .await
            .unwrap();
        let snapshot = explorer.snapshot().await;
        let id = snapshot.tables[0].rows[0].values["id"].clone();
        assert!(!id.is_empty());
        assert_eq!(snapshot.tables[0].rows[0].values["name"], "First");

        explorer
            .update_record(
                "items",
                &id,
                &values(&[("id", ""), ("name", "Updated"), ("future", "visible")]),
            )
            .await
            .unwrap();
        let updated = explorer.snapshot().await;
        assert_eq!(updated.tables[0].rows[0].values["id"], id);
        assert_eq!(updated.tables[0].rows[0].values["name"], "Updated");
        assert_eq!(updated.tables[0].rows[0].values["details"], "Initial");
        assert_eq!(updated.tables[0].rows[0].values["future"], "visible");
        assert!(updated.tables[0].columns.contains(&"future".to_string()));

        explorer.delete_record("items", &id).await.unwrap();
        assert!(explorer.snapshot().await.tables[0].rows.is_empty());
    }

    #[tokio::test]
    async fn crud_rejects_unknown_tables_records_and_invalid_metadata() {
        let tempdir = tempdir().unwrap();
        write_schema(tempdir.path(), "items", item_schema("Items", false));
        let explorer = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/items.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .unwrap();

        let create_error = explorer
            .create_record("missing", &values(&[("name", "Unknown")]))
            .await
            .unwrap_err();
        assert!(create_error.contains("schema for collection 'missing'"));
        assert!(explorer
            .create_record("items", &values(&[("details", "Missing name")]))
            .await
            .unwrap_err()
            .contains("metadata failed validation"));

        let update_error = explorer
            .update_record("items", "not-there", &values(&[("name", "Missing")]))
            .await
            .unwrap_err();
        assert_eq!(update_error, "record not found");
        let delete_error = explorer
            .delete_record("items", "not-there")
            .await
            .unwrap_err();
        assert_eq!(delete_error, "record not found");
        assert!(explorer
            .update_record("missing", "anything", &values(&[("name", "Unknown")]))
            .await
            .is_err());
        assert!(explorer.delete_record("missing", "anything").await.is_err());
    }

    #[tokio::test]
    async fn reload_collection_refreshes_existing_table_and_preserves_rows() {
        let tempdir = tempdir().unwrap();
        write_schema(tempdir.path(), "items", item_schema("Old Items", false));
        let explorer = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/items.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .unwrap();
        explorer
            .create_record("items", &values(&[("name", "Persisted")]))
            .await
            .unwrap();

        write_schema(
            tempdir.path(),
            "items",
            json!({
                "title": "New Items",
                "type": "object",
                "properties": {
                    "id": {"type":"string"},
                    "name": {"type":"string"},
                    "category": {"type":"string"}
                },
                "required": ["name"],
                "additionalProperties": true
            }),
        );
        explorer
            .reload_collection(tempdir.path(), "schemas/items.schema.json")
            .await
            .unwrap();

        let snapshot = explorer.snapshot().await;
        assert_eq!(snapshot.tables.len(), 1);
        assert_eq!(snapshot.tables[0].title, "New Items");
        assert_eq!(
            snapshot.tables[0].columns,
            vec!["category", "id", "name"]
        );
        assert_eq!(snapshot.tables[0].rows[0].values["name"], "Persisted");
        assert_eq!(snapshot.active_table, "items");
    }

    #[tokio::test]
    async fn reload_reports_missing_invalid_and_unusable_schemas() {
        let tempdir = tempdir().unwrap();
        let explorer =
            ExplorerState::initialize(config(Vec::new()), tempdir.path().to_path_buf())
                .await
                .unwrap();

        assert!(explorer
            .reload_collection(tempdir.path(), "schemas/missing.schema.json")
            .await
            .unwrap_err()
            .contains("No such file"));

        std::fs::create_dir_all(tempdir.path().join("schemas")).unwrap();
        std::fs::write(
            tempdir.path().join("schemas/broken.schema.json"),
            "{not json",
        )
        .unwrap();
        assert!(explorer
            .reload_collection(tempdir.path(), "schemas/broken.schema.json")
            .await
            .is_err());

        write_schema(tempdir.path(), "invalid", json!({"type": 12}));
        assert!(explorer
            .reload_collection(tempdir.path(), "schemas/invalid.schema.json")
            .await
            .unwrap_err()
            .contains("failed to compile schema"));
    }

    #[tokio::test]
    async fn snapshots_include_generated_unknown_field_columns() {
        let tempdir = tempdir().unwrap();
        write_schema(tempdir.path(), "items", item_schema("Items", false));
        let explorer = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/items.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .unwrap();
        explorer
            .storage
            .create_json_record(
                "items",
                json!({"name":"Extended","experimental":{"enabled":true},"score":4}),
            )
            .await
            .unwrap();

        let snapshot = explorer.snapshot().await;
        let table = &snapshot.tables[0];
        assert!(table.columns.contains(&"experimental".to_string()));
        assert!(table.columns.contains(&"score".to_string()));
        assert_eq!(
            table.rows[0].values["experimental"],
            r#"{"enabled":true}"#
        );
        assert_eq!(table.rows[0].values["score"], "4");
    }

    #[tokio::test]
    async fn snapshots_read_json_and_file_backed_records() {
        let tempdir = tempdir().unwrap();
        write_schema(tempdir.path(), "json_items", item_schema("JSON", false));
        write_schema(tempdir.path(), "files", item_schema("Files", true));
        let explorer = ExplorerState::initialize(
            config(vec![
                PathBuf::from("schemas/json_items.schema.json"),
                PathBuf::from("schemas/files.schema.json"),
            ]),
            tempdir.path().to_path_buf(),
        )
        .await
        .unwrap();

        explorer
            .storage
            .store_record(
                "json_items",
                json!({"id":"json-a","name":"Metadata only"}),
                empty(),
            )
            .await
            .unwrap();
        let stored = explorer
            .storage
            .store_record(
                "files",
                json!({"id":"file-a","name":"With payload"}),
                &b"payload"[..],
            )
            .await
            .unwrap();
        assert_eq!(stored.bytes_written, 7);
        assert_eq!(
            std::fs::read(stored.payload_path.as_ref().unwrap()).unwrap(),
            b"payload"
        );

        let snapshot = explorer.snapshot().await;
        let json_table = snapshot
            .tables
            .iter()
            .find(|table| table.schema_name == "json_items")
            .unwrap();
        assert_eq!(json_table.rows[0].values["name"], "Metadata only");
        let file_table = snapshot
            .tables
            .iter()
            .find(|table| table.schema_name == "files")
            .unwrap();
        assert_eq!(file_table.rows[0].values["name"], "With payload");
    }

    #[tokio::test]
    async fn snapshots_read_existing_collection_table_rows() {
        let tempdir = tempdir().unwrap();
        write_schema(tempdir.path(), "seeded", item_schema("Seeded", false));
        let explorer = ExplorerState::initialize(
            config(vec![PathBuf::from("schemas/seeded.schema.json")]),
            tempdir.path().to_path_buf(),
        )
        .await
        .unwrap();
        sqlx::query(
            r#"
            INSERT INTO seeded (id, name, details, created_at)
            VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)
            "#,
        )
        .bind("seeded-a")
        .bind("Seeded item")
        .bind("From table")
        .execute(explorer.storage.pool())
        .await
        .unwrap();

        let snapshot = explorer.snapshot().await;
        assert_eq!(snapshot.tables[0].rows.len(), 1);
        assert_eq!(snapshot.tables[0].rows[0].values["id"], "seeded-a");
        assert_eq!(snapshot.tables[0].rows[0].values["name"], "Seeded item");

        explorer
            .update_record(
                "seeded",
                "seeded-a",
                &values(&[("name", "Updated seed")]),
            )
            .await
            .unwrap();
        assert_eq!(
            explorer.snapshot().await.tables[0].rows[0].values["name"],
            "Updated seed"
        );
    }
}

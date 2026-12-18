use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row, SqlitePool};

use api_basement::config::AppConfig;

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
    pool: SqlitePool,
    snapshot: ExplorerCatalogSnapshot,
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

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS records (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                collection_id TEXT NOT NULL,
                metadata_json TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                payload_path TEXT,
                bytes_written INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )
            "#,
        )
        .execute(&pool)
        .await
        .map_err(io_error)?;

        let mut tables = Vec::new();

        for schema_path in &config.schema_paths {
            let schema_file = resolve_path(&config_dir, schema_path);
            let schema_name = schema_table_name(&schema_file);
            let schema_json = std::fs::read_to_string(&schema_file)?;
            let schema_value: serde_json::Value = serde_json::from_str(&schema_json)?;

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

            seed_table(&pool, &schema_name, &columns).await.map_err(io_error)?;

            let snapshot = build_snapshot(&pool, &schema_name, &title, &columns)
                .await
                .map_err(io_error)?;

            tables.push(snapshot);
        }

        let active_table = tables
            .first()
            .map(|table| table.schema_name.clone())
            .unwrap_or_else(|| "objects".to_string());

        let snapshot = ExplorerCatalogSnapshot {
            active_table,
            tables,
        };

        Ok(Self { pool, snapshot })
    }

    pub async fn snapshot(&self) -> ExplorerCatalogSnapshot {
        let mut tables = Vec::new();

        for table in &self.snapshot.tables {
            let refreshed = build_snapshot(
                &self.pool,
                &table.schema_name,
                &table.title,
                &table.columns,
            )
            .await
            .expect("explorer snapshot should be queryable");

            tables.push(refreshed);
        }

        ExplorerCatalogSnapshot {
            active_table: self.snapshot.active_table.clone(),
            tables,
        }
    }

    pub async fn create_record(
        &self,
        table_name: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let columns = self.table_columns(table_name)?;
        let mut values = values.clone();
        if !values.contains_key("id") || values.get("id").map(|value| value.trim().is_empty()).unwrap_or(true) {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            values.insert("id".to_string(), format!("{nanos}"));
        }
        let bind_values = columns
            .iter()
            .map(|column| values.get(column).cloned().unwrap_or_default())
            .collect::<Vec<_>>();

        let insert_columns = columns
            .iter()
            .map(|column| format!("\"{column}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let placeholders = (1..=columns.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!(
            "INSERT INTO {table_name} ({insert_columns}) VALUES ({placeholders})"
        );
        let mut query_builder = sqlx::query(&query);
        for value in bind_values {
            query_builder = query_builder.bind(value);
        }

        query_builder.execute(&self.pool).await.map_err(|error| error.to_string())?;

        let metadata = serde_json::Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), serde_json::Value::String(value.clone())))
                .collect::<serde_json::Map<_, _>>(),
        );
        sqlx::query(
            r#"
            INSERT INTO records (collection_id, metadata_json, payload_json, payload_path, bytes_written)
            VALUES (?1, ?2, ?3, NULL, 0)
            "#,
        )
        .bind(table_name)
        .bind(metadata.to_string())
        .bind("{\"stored\":false,\"bytes_written\":0}")
        .execute(&self.pool)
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
        let columns = self.table_columns(table_name)?;
        let mut values = values.clone();
        if !values.contains_key("id") || values.get("id").map(|value| value.trim().is_empty()).unwrap_or(true) {
            values.insert("id".to_string(), original_id.to_string());
        }
        let bind_values = columns
            .iter()
            .map(|column| values.get(column).cloned().unwrap_or_default())
            .collect::<Vec<_>>();

        let set_clause = columns
            .iter()
            .map(|column| format!("\"{column}\" = ?"))
            .collect::<Vec<_>>()
            .join(", ");

        let query = format!("UPDATE {table_name} SET {set_clause} WHERE id = ?");
        let mut query_builder = sqlx::query(&query);
        for value in bind_values {
            query_builder = query_builder.bind(value);
        }
        query_builder = query_builder.bind(original_id);

        query_builder.execute(&self.pool).await.map_err(|error| error.to_string())?;

        let metadata = serde_json::Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), serde_json::Value::String(value.clone())))
                .collect::<serde_json::Map<_, _>>(),
        );
        sqlx::query(
            r#"
            UPDATE records
            SET metadata_json = ?1
            WHERE collection_id = ?2
              AND (CAST(id AS TEXT) = ?3 OR json_extract(metadata_json, '$.id') = ?3)
            "#,
        )
        .bind(metadata.to_string())
        .bind(table_name)
        .bind(original_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;

        Ok(())
    }

    pub async fn delete_record(&self, table_name: &str, id: &str) -> Result<(), String> {
        let _ = self.table_columns(table_name)?;
        let query = format!("DELETE FROM {table_name} WHERE id = ?1");

        sqlx::query(&query)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;

        sqlx::query(
            r#"
            DELETE FROM records
            WHERE collection_id = ?1
              AND (CAST(id AS TEXT) = ?2 OR json_extract(metadata_json, '$.id') = ?2)
            "#,
        )
        .bind(table_name)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;

        Ok(())
    }

    fn table_columns(&self, table_name: &str) -> Result<&[String], String> {
        self.snapshot
            .tables
            .iter()
            .find(|table| table.schema_name == table_name)
            .map(|table| table.columns.as_slice())
            .ok_or_else(|| format!("unknown table '{table_name}'"))
    }
}

async fn seed_table(
    pool: &SqlitePool,
    table_name: &str,
    columns: &[String],
) -> Result<(), sqlx::Error> {
    let column_sql = columns
        .iter()
        .map(|column| {
            if column == "id" {
                format!("\"{column}\" TEXT PRIMARY KEY")
            } else {
                format!("\"{column}\" TEXT NOT NULL")
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    sqlx::query(&format!(
        r#"
        CREATE TABLE IF NOT EXISTS {table_name} (
            {column_sql}
        )
        "#,
    ))
    .execute(pool)
    .await?;

    let existing_count: (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {table_name}"))
        .fetch_one(pool)
        .await?;

    if existing_count.0 == 0 {
        let insert_columns = columns
            .iter()
            .map(|column| format!("\"{column}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let values = (1..=columns.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let query = format!("INSERT INTO {table_name} ({insert_columns}) VALUES ({values})");

        let mut query_builder = sqlx::query(&query);
        for column in columns {
            let value = if column == "id" {
                "001"
            } else if column == "name" {
                "api_basement Object"
            } else {
                "Active"
            };
            query_builder = query_builder.bind(value);
        }
        query_builder.execute(pool).await?;
    }

    Ok(())
}

async fn build_snapshot(
    pool: &SqlitePool,
    table_name: &str,
    title: &str,
    columns: &[String],
) -> Result<ExplorerSnapshot, sqlx::Error> {
    let record_rows = sqlx::query(
        r#"
        SELECT id, metadata_json
        FROM records
        WHERE collection_id = ?1
        ORDER BY id ASC
        "#,
    )
    .bind(table_name)
    .fetch_all(pool)
    .await?;

    let mut rows = Vec::new();
    let mut seen_ids = std::collections::BTreeSet::new();
    for record_row in record_rows {
        let integer_id: i64 = record_row.try_get("id")?;
        let metadata_json: String = record_row.try_get("metadata_json")?;
        let mut values = BTreeMap::new();
        if let Ok(metadata) = serde_json::from_str::<serde_json::Value>(&metadata_json) {
            if let Some(object) = metadata.as_object() {
                for (key, value) in object {
                    values.insert(
                        key.clone(),
                        match value {
                            serde_json::Value::String(text) => text.clone(),
                            serde_json::Value::Null => String::new(),
                            other => other.to_string(),
                        },
                    );
                }
            }
        }
        values.entry("id".to_string())
            .or_insert_with(|| integer_id.to_string());
        if let Some(id) = values.get("id").cloned() {
            seen_ids.insert(id);
        }
        rows.push(ExplorerRow { values });
    }

    let query = format!("SELECT * FROM {table_name} ORDER BY 1 ASC");
    let table_rows = sqlx::query(&query).fetch_all(pool).await?;
    for row in table_rows {
        let mut values = BTreeMap::new();
        for (index, column) in row.columns().iter().enumerate() {
            let value = cell_to_string(&row, index);
            values.insert(column.name().to_string(), value);
        }
        if let Some(id) = values.get("id").cloned() {
            if seen_ids.contains(&id) {
                continue;
            }
        }
        rows.push(ExplorerRow { values });
    }

    Ok(ExplorerSnapshot {
        schema_name: table_name.to_string(),
        title: title.to_string(),
        columns: columns.to_vec(),
        rows,
    })
}

fn cell_to_string(row: &sqlx::sqlite::SqliteRow, index: usize) -> String {
    if let Ok(Some(value)) = row.try_get::<Option<String>, _>(index) {
        return value;
    }

    if let Ok(Some(value)) = row.try_get::<Option<i64>, _>(index) {
        return value.to_string();
    }

    if let Ok(Some(value)) = row.try_get::<Option<f64>, _>(index) {
        return value.to_string();
    }

    if let Ok(Some(value)) = row.try_get::<Option<bool>, _>(index) {
        return value.to_string();
    }

    String::new()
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

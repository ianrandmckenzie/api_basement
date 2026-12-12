use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row, SqlitePool};

use cloud_shell_cli::config::AppConfig;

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
        let db_path = explorer_dir.join("desktop.sqlite");

        let connect_options = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(connect_options)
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
        Ok(())
    }

    pub async fn update_record(
        &self,
        table_name: &str,
        original_id: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let columns = self.table_columns(table_name)?;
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
    let query = format!("SELECT * FROM {table_name} ORDER BY 1 ASC");
    let rows = sqlx::query(&query).fetch_all(pool).await?;

    let rows = rows
        .into_iter()
        .map(|row| {
            let mut values = BTreeMap::new();

            for (index, column) in row.columns().iter().enumerate() {
                let value = cell_to_string(&row, index);
                values.insert(column.name().to_string(), value);
            }

            ExplorerRow { values }
        })
        .collect::<Vec<_>>();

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

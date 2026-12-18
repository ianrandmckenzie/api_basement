use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use jsonschema::JSONSchema;
use serde_json::{json, Map, Value};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Column, Row, SqlitePool};
use thiserror::Error;
use tokio::fs;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

const STREAM_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Clone)]
pub struct StorageEngine {
    pool: SqlitePool,
    schemas: Arc<HashMap<String, CollectionSchema>>,
    storage_dir: PathBuf,
}

pub struct CollectionSchema {
    validator: JSONSchema,
    file_upload: bool,
    property_names: Vec<String>,
}

#[derive(Debug)]
pub struct StoredRecord {
    pub id: i64,
    pub payload_path: Option<PathBuf>,
    pub bytes_written: u64,
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("schema for collection '{collection_id}' was not loaded")]
    MissingSchema { collection_id: String },
    #[error("failed to compile schema: {message}")]
    SchemaCompile { message: String },
    #[error("metadata failed validation: {message}")]
    MetadataValidation { message: String },
    #[error("database error: {source}")]
    Sqlx {
        #[source]
        source: sqlx::Error,
    },
    #[error("io error: {source}")]
    Io {
        #[source]
        source: std::io::Error,
    },
}

impl StorageEngine {
    pub async fn new(
        pool: SqlitePool,
        schemas: HashMap<String, CollectionSchema>,
        storage_dir: impl Into<PathBuf>,
    ) -> Result<Self, StorageError> {
        let engine = Self {
            pool,
            schemas: Arc::new(schemas),
            storage_dir: storage_dir.into(),
        };

        engine.initialize().await?;
        Ok(engine)
    }

    pub async fn in_memory(
        schemas: HashMap<String, CollectionSchema>,
        storage_dir: impl Into<PathBuf>,
    ) -> Result<Self, StorageError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .map_err(|source| StorageError::Sqlx { source })?;

        Self::new(pool, schemas, storage_dir).await
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub fn collection_schema_from_value(
        schema_json: Value,
    ) -> Result<CollectionSchema, StorageError> {
        let file_upload = schema_json
            .get("x-file-upload")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || schema_json
                .get("cloudShell")
                .and_then(|value| value.get("fileUpload"))
                .and_then(Value::as_bool)
                .unwrap_or(false);

        let property_names = schema_json
            .get("properties")
            .and_then(Value::as_object)
            .map(|properties| properties.keys().cloned().collect())
            .unwrap_or_default();

        let validator =
            JSONSchema::compile(&schema_json).map_err(|source| StorageError::SchemaCompile {
                message: source.to_string(),
            })?;

        Ok(CollectionSchema {
            validator,
            file_upload,
            property_names,
        })
    }

    pub async fn list_records(&self, collection_id: &str) -> Result<Vec<Value>, StorageError> {
        let rows = sqlx::query(
            r#"
            SELECT id, metadata_json
            FROM records
            WHERE collection_id = ?1
            ORDER BY id ASC
            "#,
        )
        .bind(collection_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let mut records = Vec::with_capacity(rows.len());
        let mut seen_record_ids = std::collections::BTreeSet::new();
        for row in rows {
            let integer_id: i64 =
                sqlx::Row::try_get(&row, "id").map_err(|source| StorageError::Sqlx { source })?;
            let metadata_json: String = sqlx::Row::try_get(&row, "metadata_json")
                .map_err(|source| StorageError::Sqlx { source })?;
            let mut metadata: Value =
                serde_json::from_str(&metadata_json).unwrap_or_else(|_| json!({}));
            if let Value::Object(map) = &mut metadata {
                map.entry("id".to_string())
                    .or_insert(Value::String(integer_id.to_string()));
            }
            if let Value::Object(map) = &metadata {
                if let Some(id) = map.get("id") {
                    seen_record_ids.insert(json_value_to_text(id));
                }
            }
            records.push(metadata);
        }

        let table_rows = sqlx::query(&format!(
            "SELECT * FROM {} ORDER BY 1 ASC",
            quoted_identifier(collection_id)
        ))
        .fetch_all(&self.pool)
        .await;
        if let Ok(table_rows) = table_rows {
            for row in table_rows {
                let mut object = Map::new();
                for (index, column) in row.columns().iter().enumerate() {
                    object.insert(column.name().to_string(), table_cell_to_json(&row, index));
                }
                let object_id = object.get("id").map(json_value_to_text).unwrap_or_default();
                if !object_id.is_empty() && seen_record_ids.contains(&object_id) {
                    continue;
                }
                records.push(Value::Object(object));
            }
        }

        Ok(records)
    }

    pub async fn get_record(
        &self,
        collection_id: &str,
        id: &str,
    ) -> Result<Option<Value>, StorageError> {
        let rows = sqlx::query(
            r#"
            SELECT id, metadata_json
            FROM records
            WHERE collection_id = ?1
              AND (CAST(id AS TEXT) = ?2 OR json_extract(metadata_json, '$.id') = ?2)
            LIMIT 1
            "#,
        )
        .bind(collection_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let Some(row) = rows.into_iter().next() else {
            return Ok(None);
        };

        let integer_id: i64 =
            sqlx::Row::try_get(&row, "id").map_err(|source| StorageError::Sqlx { source })?;
        let metadata_json: String = sqlx::Row::try_get(&row, "metadata_json")
            .map_err(|source| StorageError::Sqlx { source })?;
        let mut metadata: Value =
            serde_json::from_str(&metadata_json).unwrap_or_else(|_| json!({}));
        if let Value::Object(map) = &mut metadata {
            map.entry("id".to_string())
                .or_insert(Value::String(integer_id.to_string()));
        }
        Ok(Some(metadata))
    }

    pub async fn get_record_with_payload(
        &self,
        collection_id: &str,
        id: &str,
    ) -> Result<Option<(i64, Value, Option<PathBuf>, i64)>, StorageError> {
        let row = sqlx::query(
            r#"
            SELECT id, metadata_json, payload_path, bytes_written
            FROM records
            WHERE collection_id = ?1
              AND (CAST(id AS TEXT) = ?2 OR json_extract(metadata_json, '$.id') = ?2)
            LIMIT 1
            "#,
        )
        .bind(collection_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let Some(row) = row else {
            return Ok(None);
        };

        let integer_id: i64 =
            sqlx::Row::try_get(&row, "id").map_err(|source| StorageError::Sqlx { source })?;
        let metadata_json: String = sqlx::Row::try_get(&row, "metadata_json")
            .map_err(|source| StorageError::Sqlx { source })?;
        let payload_path: Option<String> = sqlx::Row::try_get(&row, "payload_path")
            .map_err(|source| StorageError::Sqlx { source })?;
        let bytes_written: i64 = sqlx::Row::try_get(&row, "bytes_written")
            .map_err(|source| StorageError::Sqlx { source })?;
        let metadata: Value = serde_json::from_str(&metadata_json).unwrap_or_else(|_| json!({}));

        Ok(Some((
            integer_id,
            metadata,
            payload_path.map(PathBuf::from),
            bytes_written,
        )))
    }

    pub async fn create_json_record(
        &self,
        collection_id: &str,
        metadata: Value,
    ) -> Result<Value, StorageError> {
        let schema =
            self.schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;
        schema.validate(&metadata)?;

        self.ensure_collection_table(collection_id).await?;

        let result = sqlx::query(
            r#"
            INSERT INTO records (collection_id, metadata_json, payload_json, payload_path, bytes_written)
            VALUES (?1, ?2, ?3, NULL, 0)
            "#,
        )
        .bind(collection_id)
        .bind(metadata.to_string())
        .bind(json!({"stored": false, "bytes_written": 0}).to_string())
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let integer_id = result.last_insert_rowid();
        self.sync_collection_table(collection_id, integer_id, &metadata)
            .await?;

        let mut created = metadata;
        if let Value::Object(map) = &mut created {
            map.entry("id".to_string())
                .or_insert(Value::String(integer_id.to_string()));
        }
        Ok(created)
    }

    pub async fn update_json_record(
        &self,
        collection_id: &str,
        id: &str,
        metadata: Value,
    ) -> Result<Option<Value>, StorageError> {
        let schema =
            self.schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;
        schema.validate(&metadata)?;

        let found = self.get_record_with_payload(collection_id, id).await?;
        let Some((integer_id, old_metadata, _, _)) = found else {
            return Ok(None);
        };

        if let Some(old_id) = old_metadata
            .get("id")
            .map(json_value_to_text)
            .filter(|value| !value.is_empty())
        {
            let _ = sqlx::query(&format!(
                "DELETE FROM {} WHERE id = ?1",
                quoted_identifier(collection_id)
            ))
            .bind(old_id)
            .execute(&self.pool)
            .await;
        }

        sqlx::query(
            r#"
            UPDATE records
            SET metadata_json = ?1
            WHERE id = ?2
            "#,
        )
        .bind(metadata.to_string())
        .bind(integer_id)
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        self.sync_collection_table(collection_id, integer_id, &metadata)
            .await?;

        let mut updated = metadata;
        if let Value::Object(map) = &mut updated {
            map.entry("id".to_string())
                .or_insert(Value::String(integer_id.to_string()));
        }
        Ok(Some(updated))
    }

    pub async fn delete_json_record(
        &self,
        collection_id: &str,
        id: &str,
    ) -> Result<bool, StorageError> {
        let found = self.get_record_with_payload(collection_id, id).await?;
        let Some((integer_id, metadata, payload_path, _)) = found else {
            return Ok(false);
        };

        sqlx::query("DELETE FROM records WHERE id = ?1")
            .bind(integer_id)
            .execute(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;

        sqlx::query(&format!(
            "DELETE FROM {} WHERE id = ?1",
            quoted_identifier(collection_id)
        ))
        .bind(id)
        .execute(&self.pool)
        .await
        .ok();
        if let Some(record_id) = metadata
            .get("id")
            .map(json_value_to_text)
            .filter(|value| !value.is_empty())
        {
            let _ = sqlx::query(&format!(
                "DELETE FROM {} WHERE id = ?1",
                quoted_identifier(collection_id)
            ))
            .bind(record_id)
            .execute(&self.pool)
            .await;
        }

        if let Some(payload_path) = payload_path {
            let _ = fs::remove_file(payload_path).await;
        }

        Ok(true)
    }

    pub async fn replace_payload(
        &self,
        collection_id: &str,
        id: &str,
        payload: &[u8],
    ) -> Result<Option<(i64, PathBuf)>, StorageError> {
        let found = self.get_record_with_payload(collection_id, id).await?;
        let Some((integer_id, _, old_payload_path, _)) = found else {
            return Ok(None);
        };

        let file_path = self.next_payload_path(collection_id);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|source| StorageError::Io { source })?;
        }

        fs::write(&file_path, payload)
            .await
            .map_err(|source| StorageError::Io { source })?;

        let bytes_written = payload.len() as i64;
        sqlx::query(
            r#"
            UPDATE records
            SET payload_json = ?1, payload_path = ?2, bytes_written = ?3
            WHERE id = ?4
            "#,
        )
        .bind(
            json!({"stored": true, "file_path": file_path, "bytes_written": bytes_written})
                .to_string(),
        )
        .bind(file_path.to_string_lossy().to_string())
        .bind(bytes_written)
        .bind(integer_id)
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if let Some(old_payload_path) = old_payload_path {
            let _ = fs::remove_file(old_payload_path).await;
        }

        Ok(Some((bytes_written, file_path)))
    }

    pub async fn delete_payload(
        &self,
        collection_id: &str,
        id: &str,
    ) -> Result<bool, StorageError> {
        let found = self.get_record_with_payload(collection_id, id).await?;
        let Some((integer_id, _, payload_path, _)) = found else {
            return Ok(false);
        };

        sqlx::query(
            r#"
            UPDATE records
            SET payload_json = ?1, payload_path = NULL, bytes_written = 0
            WHERE id = ?2
            "#,
        )
        .bind(json!({"stored": false, "bytes_written": 0}).to_string())
        .bind(integer_id)
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if let Some(payload_path) = payload_path {
            let _ = fs::remove_file(payload_path).await;
        }

        Ok(true)
    }

    pub async fn store_record<R>(
        &self,
        collection_id: &str,
        metadata: Value,
        mut payload_stream: R,
    ) -> Result<StoredRecord, StorageError>
    where
        R: AsyncRead + Unpin + Send,
    {
        let schema =
            self.schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;

        schema.validate(&metadata)?;

        fs::create_dir_all(&self.storage_dir)
            .await
            .map_err(|source| StorageError::Io { source })?;

        let mut payload_path = None;
        let mut bytes_written = 0_u64;

        let payload_json = if schema.file_upload {
            let file_path = self.next_payload_path(collection_id);
            if let Some(parent) = file_path.parent() {
                fs::create_dir_all(parent)
                    .await
                    .map_err(|source| StorageError::Io { source })?;
            }

            let mut file = fs::File::create(&file_path)
                .await
                .map_err(|source| StorageError::Io { source })?;

            let mut buffer = vec![0_u8; STREAM_CHUNK_SIZE];
            loop {
                let bytes_read = payload_stream
                    .read(&mut buffer)
                    .await
                    .map_err(|source| StorageError::Io { source })?;

                if bytes_read == 0 {
                    break;
                }

                file.write_all(&buffer[..bytes_read])
                    .await
                    .map_err(|source| StorageError::Io { source })?;
                bytes_written += bytes_read as u64;
            }

            file.flush()
                .await
                .map_err(|source| StorageError::Io { source })?;

            payload_path = Some(file_path.clone());

            json!({
                "stored": true,
                "file_path": file_path,
                "bytes_written": bytes_written,
            })
        } else {
            json!({
                "stored": false,
                "bytes_written": bytes_written,
            })
        };

        let result = sqlx::query(
            r#"
            INSERT INTO records (collection_id, metadata_json, payload_json, payload_path, bytes_written)
            VALUES (?1, ?2, ?3, ?4, ?5)
            "#,
        )
        .bind(collection_id)
        .bind(metadata.to_string())
        .bind(payload_json.to_string())
        .bind(payload_path.as_ref().map(|path| path.to_string_lossy().to_string()))
        .bind(bytes_written as i64)
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let integer_id = result.last_insert_rowid();
        self.sync_collection_table(collection_id, integer_id, &metadata)
            .await?;

        Ok(StoredRecord {
            id: integer_id,
            payload_path,
            bytes_written,
        })
    }

    async fn initialize(&self) -> Result<(), StorageError> {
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
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let collection_ids = self.schemas.keys().cloned().collect::<Vec<_>>();
        for collection_id in collection_ids {
            self.ensure_collection_table(&collection_id).await?;
        }

        Ok(())
    }

    async fn ensure_collection_table(&self, collection_id: &str) -> Result<(), StorageError> {
        let mut column_sql = vec!["\"id\" TEXT PRIMARY KEY".to_string()];
        if let Some(schema) = self.schemas.get(collection_id) {
            for column in &schema.property_names {
                if column == "id" {
                    continue;
                }
                column_sql.push(format!("\"{}\" TEXT", column.replace('"', "\"\"")));
            }
        }
        column_sql.push("\"created_at\" TEXT".to_string());

        sqlx::query(&format!(
            "CREATE TABLE IF NOT EXISTS {} ({})",
            quoted_identifier(collection_id),
            column_sql.join(", ")
        ))
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if let Some(schema) = self.schemas.get(collection_id) {
            for column in &schema.property_names {
                if column == "id" {
                    continue;
                }
                let alter = format!(
                    "ALTER TABLE {} ADD COLUMN \"{}\" TEXT",
                    quoted_identifier(collection_id),
                    column.replace('"', "\"\"")
                );
                let _ = sqlx::query(&alter).execute(&self.pool).await;
            }
        }

        Ok(())
    }

    async fn sync_collection_table(
        &self,
        collection_id: &str,
        integer_id: i64,
        metadata: &Value,
    ) -> Result<(), StorageError> {
        self.ensure_collection_table(collection_id).await?;
        let schema =
            self.schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;

        let record_id = metadata
            .get("id")
            .map(json_value_to_text)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| integer_id.to_string());

        let mut columns = vec!["id".to_string()];
        let mut values = vec![record_id];
        for column in &schema.property_names {
            if column == "id" {
                continue;
            }
            columns.push(column.clone());
            values.push(
                metadata
                    .get(column)
                    .map(json_value_to_text)
                    .unwrap_or_default(),
            );
        }

        let insert_columns = columns
            .iter()
            .map(|column| format!("\"{}\"", column.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(", ");
        let placeholders = (1..=columns.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");

        let insert_query = format!(
            "INSERT OR REPLACE INTO {} ({insert_columns}) VALUES ({placeholders})",
            quoted_identifier(collection_id)
        );
        let mut query = sqlx::query(&insert_query);
        for value in values {
            query = query.bind(value);
        }
        query
            .execute(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;

        Ok(())
    }

    fn next_payload_path(&self, collection_id: &str) -> PathBuf {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after UNIX_EPOCH")
            .as_nanos();

        self.storage_dir
            .join(collection_id)
            .join(format!("{timestamp}.bin"))
    }
}

impl CollectionSchema {
    pub fn validate(&self, metadata: &Value) -> Result<(), StorageError> {
        self.validator.validate(metadata).map_err(|errors| {
            let message = errors
                .map(|error| error.to_string())
                .collect::<Vec<_>>()
                .join("; ");

            StorageError::MetadataValidation { message }
        })
    }
}

fn table_cell_to_json(row: &sqlx::sqlite::SqliteRow, index: usize) -> Value {
    if let Ok(value) = sqlx::Row::try_get::<Option<String>, _>(row, index) {
        return value.map(Value::String).unwrap_or(Value::Null);
    }
    if let Ok(value) = sqlx::Row::try_get::<Option<i64>, _>(row, index) {
        return value.map(Value::from).unwrap_or(Value::Null);
    }
    if let Ok(value) = sqlx::Row::try_get::<Option<f64>, _>(row, index) {
        return value.map(Value::from).unwrap_or(Value::Null);
    }
    Value::Null
}

fn json_value_to_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        other => other.to_string(),
    }
}

fn quoted_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use tokio::io::{repeat, AsyncRead, ReadBuf};

    struct GuardedReader<R> {
        inner: R,
        max_remaining: usize,
    }

    impl<R> GuardedReader<R> {
        fn new(inner: R, max_remaining: usize) -> Self {
            Self {
                inner,
                max_remaining,
            }
        }
    }

    impl<R: AsyncRead + Unpin> AsyncRead for GuardedReader<R> {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            assert!(
                buf.remaining() <= self.max_remaining,
                "storage engine requested a buffer larger than the configured chunk size"
            );

            std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
        }
    }

    #[tokio::test]
    async fn store_record_streams_large_payload_in_bounded_chunks() {
        let tempdir = tempdir().expect("tempdir should be created");
        let schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": {
                "name": { "type": "string" }
            },
            "required": ["name"],
            "additionalProperties": false,
            "x-file-upload": true
        });

        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(schema).expect("schema should compile"),
        );

        let engine = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage engine should initialize");

        let metadata = json!({"name": "Test Object"});
        let payload_size = 100_u64 * 1024 * 1024;
        let payload_stream = GuardedReader::new(repeat(0_u8).take(payload_size), STREAM_CHUNK_SIZE);

        let record = engine
            .store_record("objects", metadata, payload_stream)
            .await
            .expect("record should store successfully");

        assert_eq!(record.bytes_written, payload_size);

        let stored_path = record
            .payload_path
            .as_ref()
            .expect("payload path should be present for file uploads");

        assert!(
            stored_path.exists(),
            "payload file should be written to disk"
        );

        let metadata_row: (String,) =
            sqlx::query_as("SELECT metadata_json FROM records WHERE id = ?1")
                .bind(record.id)
                .fetch_one(&engine.pool)
                .await
                .expect("record should exist in sqlite");

        assert!(metadata_row.0.contains("Test Object"));

        let file_size = fs::metadata(stored_path)
            .await
            .expect("payload should be readable")
            .len();

        assert_eq!(file_size, payload_size);
    }

    #[tokio::test]
    async fn rejects_metadata_that_fails_schema_validation() {
        let tempdir = tempdir().expect("tempdir should be created");
        let schema = json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" }
            },
            "required": ["name"],
            "additionalProperties": false
        });

        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(schema).expect("schema should compile"),
        );

        let engine = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage engine should initialize");

        let metadata = json!({"unexpected": true});
        let payload_stream = repeat(0_u8).take(1);

        let error = engine
            .store_record("objects", metadata, payload_stream)
            .await
            .expect_err("invalid metadata should fail validation");

        match error {
            StorageError::MetadataValidation { message } => {
                assert!(message.contains("name"));
            }
            other => panic!("unexpected error: {other}"),
        }
    }
}

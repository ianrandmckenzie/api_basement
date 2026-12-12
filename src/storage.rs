use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use jsonschema::JSONSchema;
use serde_json::{json, Value};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::SqlitePool;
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

    pub fn collection_schema_from_value(schema_json: Value) -> Result<CollectionSchema, StorageError> {
        let file_upload = schema_json
            .get("x-file-upload")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || schema_json
                .get("cloudShell")
                .and_then(|value| value.get("fileUpload"))
                .and_then(Value::as_bool)
                .unwrap_or(false);

        let validator = JSONSchema::compile(&schema_json).map_err(|source| {
            StorageError::SchemaCompile {
                message: source.to_string(),
            }
        })?;

        Ok(CollectionSchema {
            validator,
            file_upload,
        })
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
        let schema = self
            .schemas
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

        Ok(StoredRecord {
            id: result.last_insert_rowid(),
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

        assert!(stored_path.exists(), "payload file should be written to disk");

        let metadata_row: (String,) = sqlx::query_as("SELECT metadata_json FROM records WHERE id = ?1")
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

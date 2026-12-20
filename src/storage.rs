use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;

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
    schemas: Arc<RwLock<HashMap<String, CollectionSchema>>>,
    storage_dir: PathBuf,
}

pub struct CollectionSchema {
    validator: JSONSchema,
    file_upload: bool,
    property_names: Vec<String>,
    cascade_remove_from: Vec<String>,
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
            schemas: Arc::new(RwLock::new(schemas)),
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

    pub async fn add_collection_schema(
        &self,
        collection_id: &str,
        schema_json: Value,
    ) -> Result<(), StorageError> {
        let schema = Self::collection_schema_from_value(schema_json)?;
        self.schemas
            .write()
            .await
            .insert(collection_id.to_string(), schema);
        self.ensure_collection_table(collection_id).await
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

        let cascade_remove_from = schema_json
            .get("x-cascade-remove-from")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let mut validator_schema = schema_json.clone();
        if let Value::Object(schema) = &mut validator_schema {
            schema.insert("additionalProperties".to_string(), Value::Bool(true));
        }
        let validator = JSONSchema::compile(&validator_schema).map_err(|source| {
            StorageError::SchemaCompile {
                message: source.to_string(),
            }
        })?;

        Ok(CollectionSchema {
            validator,
            file_upload,
            property_names,
            cascade_remove_from,
        })
    }

    pub async fn list_records(&self, collection_id: &str) -> Result<Vec<Value>, StorageError> {
        let rows = sqlx::query(
            r#"
            SELECT id, data_json, metadata_json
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
            let metadata_json: Option<String> = sqlx::Row::try_get(&row, "data_json")
                .ok()
                .or_else(|| sqlx::Row::try_get(&row, "metadata_json").ok());
            let mut metadata: Value = metadata_json
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| json!({}));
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
            SELECT id, data_json, metadata_json
            FROM records
            WHERE collection_id = ?1
              AND (CAST(id AS TEXT) = ?2 OR json_extract(COALESCE(data_json, metadata_json), '$.id') = ?2)
            LIMIT 1
            "#,
        )
        .bind(collection_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if let Some(row) = rows.into_iter().next() {
            let integer_id: i64 =
                sqlx::Row::try_get(&row, "id").map_err(|source| StorageError::Sqlx { source })?;
            let metadata_json: Option<String> = sqlx::Row::try_get(&row, "data_json")
                .ok()
                .or_else(|| sqlx::Row::try_get(&row, "metadata_json").ok());
            let mut metadata: Value = metadata_json
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| json!({}));
            if let Value::Object(map) = &mut metadata {
                map.entry("id".to_string())
                    .or_insert(Value::String(integer_id.to_string()));
            }
            return Ok(Some(metadata));
        }

        self.get_collection_table_record(collection_id, id).await
    }

    async fn get_collection_table_record(
        &self,
        collection_id: &str,
        id: &str,
    ) -> Result<Option<Value>, StorageError> {
        let row = sqlx::query(&format!(
            "SELECT * FROM {} WHERE id = ?1 LIMIT 1",
            quoted_identifier(collection_id)
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let Some(row) = row else {
            return Ok(None);
        };
        let mut metadata = Map::new();
        for (index, column) in row.columns().iter().enumerate() {
            let value = table_cell_to_json(&row, index);
            if !value.is_null() || column.name() == "id" {
                metadata.insert(column.name().to_string(), value);
            }
        }
        let mut metadata = Value::Object(metadata);
        if let Value::Object(map) = &mut metadata {
            map.entry("id".to_string())
                .or_insert(Value::String(id.to_string()));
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
            SELECT id, data_json, metadata_json, payload_path, bytes_written
            FROM records
            WHERE collection_id = ?1
              AND (CAST(id AS TEXT) = ?2 OR json_extract(COALESCE(data_json, metadata_json), '$.id') = ?2)
            LIMIT 1
            "#,
        )
        .bind(collection_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if let Some(row) = row {
            let integer_id: i64 =
                sqlx::Row::try_get(&row, "id").map_err(|source| StorageError::Sqlx { source })?;
            let metadata_json: Option<String> = sqlx::Row::try_get(&row, "data_json")
                .ok()
                .or_else(|| sqlx::Row::try_get(&row, "metadata_json").ok());
            let payload_path: Option<String> = sqlx::Row::try_get(&row, "payload_path")
                .map_err(|source| StorageError::Sqlx { source })?;
            let bytes_written: i64 = sqlx::Row::try_get(&row, "bytes_written")
                .map_err(|source| StorageError::Sqlx { source })?;
            let metadata: Value = metadata_json
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| json!({}));

            return Ok(Some((
                integer_id,
                metadata,
                payload_path.map(PathBuf::from),
                bytes_written,
            )));
        }

        let Some(metadata) = self.get_collection_table_record(collection_id, id).await? else {
            return Ok(None);
        };
        Ok(Some((0, metadata, None, 0)))
    }

    pub async fn get_record_file(
        &self,
        collection_id: &str,
        id: &str,
    ) -> Result<Option<(i64, Value, Option<PathBuf>, i64, String)>, StorageError> {
        let row = sqlx::query(
            r#"
            SELECT id, data_json, metadata_json, payload_path, bytes_written, content_type
            FROM records
            WHERE collection_id = ?1
              AND (CAST(id AS TEXT) = ?2 OR json_extract(COALESCE(data_json, metadata_json), '$.id') = ?2)
            LIMIT 1
            "#,
        )
        .bind(collection_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if let Some(row) = row {
            let integer_id: i64 =
                sqlx::Row::try_get(&row, "id").map_err(|source| StorageError::Sqlx { source })?;
            let metadata_json: Option<String> = sqlx::Row::try_get(&row, "data_json")
                .ok()
                .or_else(|| sqlx::Row::try_get(&row, "metadata_json").ok());
            let payload_path: Option<String> = sqlx::Row::try_get(&row, "payload_path")
                .map_err(|source| StorageError::Sqlx { source })?;
            let bytes_written: i64 = sqlx::Row::try_get(&row, "bytes_written")
                .map_err(|source| StorageError::Sqlx { source })?;
            let content_type: String = sqlx::Row::try_get(&row, "content_type")
                .unwrap_or_else(|_| "application/octet-stream".to_string());
            let metadata = metadata_json
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_else(|| json!({}));
            return Ok(Some((
                integer_id,
                metadata,
                payload_path.map(PathBuf::from),
                bytes_written,
                content_type,
            )));
        }

        let Some(metadata) = self.get_collection_table_record(collection_id, id).await? else {
            return Ok(None);
        };
        Ok(Some((
            0,
            metadata,
            None,
            0,
            "application/octet-stream".to_string(),
        )))
    }

    pub async fn create_json_record(
        &self,
        collection_id: &str,
        metadata: Value,
    ) -> Result<Value, StorageError> {
        {
            let schemas = self.schemas.read().await;
            let schema = schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;
            schema.validate(&metadata)?;
        };

        self.ensure_collection_table(collection_id).await?;

        let result = sqlx::query(
            r#"
            INSERT INTO records (
                collection_id, data_json, metadata_json, payload_json,
                payload_path, bytes_written, created_at, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, NULL, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            "#,
        )
        .bind(collection_id)
        .bind(metadata.to_string())
        .bind(metadata.to_string())
        .bind(json!({"stored": false, "bytes_written": 0}).to_string())
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let integer_id = result.last_insert_rowid();
        let mut created = metadata;
        if let Value::Object(map) = &mut created {
            map.entry("id".to_string())
                .or_insert(Value::String(integer_id.to_string()));
        }
        sqlx::query(
            r#"
            UPDATE records
            SET data_json = ?1,
                metadata_json = ?1,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?2
            "#,
        )
        .bind(created.to_string())
        .bind(integer_id)
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;
        self.sync_collection_table(collection_id, integer_id, &created)
            .await?;
        Ok(created)
    }

    pub async fn update_json_record(
        &self,
        collection_id: &str,
        id: &str,
        metadata: Value,
    ) -> Result<Option<Value>, StorageError> {
        {
            let schemas = self.schemas.read().await;
            schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;
        }
        let found = self.get_record_with_payload(collection_id, id).await?;
        let (integer_id, merged_metadata) = if let Some((integer_id, old_metadata, _, _)) = found {
            let mut merged = old_metadata;
            if let (Value::Object(old), Value::Object(update)) = (&mut merged, &metadata) {
                merge_json_object(old, update);
            } else {
                merged = metadata.clone();
            }
            if let Value::Object(map) = &mut merged {
                map.entry("id".to_string())
                    .or_insert(Value::String(id.to_string()));
            }
            (integer_id, merged)
        } else {
            let mut merged = metadata.clone();
            if let Value::Object(map) = &mut merged {
                map.entry("id".to_string())
                    .or_insert(Value::String(id.to_string()));
            }
            (0, merged)
        };

        {
            let schemas = self.schemas.read().await;
            let schema = schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;
            schema.validate(&merged_metadata)?;
        }

        let table_record_exists = integer_id == 0
            && self
                .get_collection_table_record(collection_id, id)
                .await?
                .is_some();
        let old_id = self
            .get_collection_table_record(collection_id, id)
            .await?
            .and_then(|record| record.get("id").map(json_value_to_text))
            .unwrap_or_else(|| id.to_string());
        if !old_id.is_empty() {
            let _ = sqlx::query(&format!(
                "DELETE FROM {} WHERE id = ?1",
                quoted_identifier(collection_id)
            ))
            .bind(old_id)
            .execute(&self.pool)
            .await;
        }

        if integer_id == 0 {
            if !table_record_exists {
                return Ok(None);
            }
            let record_id = merged_metadata
                .get("id")
                .map(json_value_to_text)
                .unwrap_or_else(|| id.to_string());
            let table_exists: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            )
            .bind(collection_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;
            if table_exists == 0 {
                return Ok(None);
            }

            let result = sqlx::query(
                r#"
                INSERT INTO records (
                    collection_id, data_json, metadata_json, payload_json,
                    payload_path, bytes_written, created_at, updated_at
                )
                VALUES (?1, ?2, ?3, ?4, NULL, 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                "#,
            )
            .bind(collection_id)
            .bind(merged_metadata.to_string())
            .bind(merged_metadata.to_string())
            .bind(json!({"stored": false, "bytes_written": 0}).to_string())
            .execute(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;
            let integer_id = result.last_insert_rowid();
            self.sync_collection_table(collection_id, integer_id, &merged_metadata)
                .await?;
            let mut updated = merged_metadata;
            if let Value::Object(map) = &mut updated {
                map.entry("id".to_string())
                    .or_insert(Value::String(record_id));
            }
            return Ok(Some(updated));
        }

        sqlx::query(
            r#"
            UPDATE records
            SET data_json = ?1,
                metadata_json = ?1,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?2
            "#,
        )
        .bind(merged_metadata.to_string())
        .bind(integer_id)
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        self.sync_collection_table(collection_id, integer_id, &merged_metadata)
            .await?;

        let mut updated = merged_metadata;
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
        let (integer_id, metadata, payload_path) =
            if let Some((integer_id, metadata, payload_path, _)) = found {
                (Some(integer_id), Some(metadata), payload_path)
            } else {
                (None, None, None)
            };

        if let Some(integer_id) = integer_id {
            sqlx::query("DELETE FROM records WHERE id = ?1")
                .bind(integer_id)
                .execute(&self.pool)
                .await
                .map_err(|source| StorageError::Sqlx { source })?;
        }

        sqlx::query(&format!(
            "DELETE FROM {} WHERE id = ?1",
            quoted_identifier(collection_id)
        ))
        .bind(id)
        .execute(&self.pool)
        .await
        .ok();
        if let Some(metadata) = metadata.as_ref() {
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
        }

        if integer_id.is_none() && metadata.is_none() {
            let table_result = sqlx::query(&format!(
                "DELETE FROM {} WHERE id = ?1",
                quoted_identifier(collection_id)
            ))
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;
            if table_result.rows_affected() == 0 {
                return Ok(false);
            }
        }

        if let Some(payload_path) = payload_path {
            let _ = fs::remove_file(payload_path).await;
        }

        if let Some(metadata) = metadata {
            let record_id = metadata
                .get("id")
                .map(json_value_to_text)
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| id.to_string());
            self.apply_cascade_cleanup(collection_id, &record_id)
                .await?;
        } else {
            self.apply_cascade_cleanup(collection_id, id).await?;
        }

        Ok(true)
    }

    pub async fn replace_payload(
        &self,
        collection_id: &str,
        id: &str,
        payload: &[u8],
    ) -> Result<Option<(i64, PathBuf)>, StorageError> {
        self.replace_payload_with_content_type(
            collection_id,
            id,
            payload,
            "application/octet-stream",
        )
        .await
    }

    pub async fn replace_payload_with_content_type(
        &self,
        collection_id: &str,
        id: &str,
        payload: &[u8],
        content_type: &str,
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

        if let Err(source) = fs::write(&file_path, payload).await {
            let _ = fs::remove_file(&file_path).await;
            return Err(StorageError::Io { source });
        }

        let bytes_written = payload.len() as i64;
        let update_result = sqlx::query(
            r#"
            UPDATE records
            SET payload_json = ?1,
                payload_path = ?2,
                bytes_written = ?3,
                content_type = ?4,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?5
            "#,
        )
        .bind(
            json!({"stored": true, "file_path": file_path, "bytes_written": bytes_written})
                .to_string(),
        )
        .bind(file_path.to_string_lossy().to_string())
        .bind(bytes_written)
        .bind(content_type)
        .bind(integer_id)
        .execute(&self.pool)
        .await;
        if let Err(source) = update_result {
            let _ = fs::remove_file(&file_path).await;
            return Err(StorageError::Sqlx { source });
        }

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
            SET payload_json = ?1,
                payload_path = NULL,
                bytes_written = 0,
                content_type = 'application/octet-stream',
                updated_at = CURRENT_TIMESTAMP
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
        payload_stream: R,
    ) -> Result<StoredRecord, StorageError>
    where
        R: AsyncRead + Unpin + Send,
    {
        self.store_record_with_content_type(
            collection_id,
            metadata,
            payload_stream,
            "application/octet-stream",
        )
        .await
    }

    pub async fn store_record_with_content_type<R>(
        &self,
        collection_id: &str,
        metadata: Value,
        mut payload_stream: R,
        content_type: &str,
    ) -> Result<StoredRecord, StorageError>
    where
        R: AsyncRead + Unpin + Send,
    {
        let file_upload = {
            let schemas = self.schemas.read().await;
            let schema = schemas
                .get(collection_id)
                .ok_or_else(|| StorageError::MissingSchema {
                    collection_id: collection_id.to_owned(),
                })?;
            schema.validate(&metadata)?;
            schema.file_upload
        };

        fs::create_dir_all(&self.storage_dir)
            .await
            .map_err(|source| StorageError::Io { source })?;

        let mut payload_path = None;
        let mut bytes_written = 0_u64;

        let payload_json = if file_upload {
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
                let bytes_read = match payload_stream.read(&mut buffer).await {
                    Ok(bytes_read) => bytes_read,
                    Err(source) => {
                        drop(file);
                        let _ = fs::remove_file(&file_path).await;
                        return Err(StorageError::Io { source });
                    }
                };

                if bytes_read == 0 {
                    break;
                }

                if let Err(source) = file.write_all(&buffer[..bytes_read]).await {
                    drop(file);
                    let _ = fs::remove_file(&file_path).await;
                    return Err(StorageError::Io { source });
                }
                bytes_written += bytes_read as u64;
            }

            if let Err(source) = file.flush().await {
                drop(file);
                let _ = fs::remove_file(&file_path).await;
                return Err(StorageError::Io { source });
            }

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

        let insert_result = sqlx::query(
            r#"
            INSERT INTO records (
                collection_id, data_json, metadata_json, payload_json,
                payload_path, bytes_written, content_type, created_at, updated_at
            )
            VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            "#,
        )
        .bind(collection_id)
        .bind(metadata.to_string())
        .bind(payload_json.to_string())
        .bind(
            payload_path
                .as_ref()
                .map(|path| path.to_string_lossy().to_string()),
        )
        .bind(bytes_written as i64)
        .bind(content_type)
        .execute(&self.pool)
        .await;
        let result = match insert_result {
            Ok(result) => result,
            Err(source) => {
                if let Some(payload_path) = &payload_path {
                    let _ = fs::remove_file(payload_path).await;
                }
                return Err(StorageError::Sqlx { source });
            }
        };

        let integer_id = result.last_insert_rowid();
        let mut stored_metadata = metadata;
        if let Value::Object(map) = &mut stored_metadata {
            map.entry("id".to_string())
                .or_insert(Value::String(integer_id.to_string()));
        }
        let _ = sqlx::query(
            r#"
            UPDATE records
            SET data_json = ?1,
                metadata_json = ?1,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?2
            "#,
        )
        .bind(stored_metadata.to_string())
        .bind(integer_id)
        .execute(&self.pool)
        .await;
        if let Err(error) = self
            .sync_collection_table(collection_id, integer_id, &stored_metadata)
            .await
        {
            let _ = sqlx::query("DELETE FROM records WHERE id = ?1")
                .bind(integer_id)
                .execute(&self.pool)
                .await;
            if let Some(payload_path) = &payload_path {
                let _ = fs::remove_file(payload_path).await;
            }
            return Err(error);
        }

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
                content_type TEXT NOT NULL DEFAULT 'application/octet-stream',
                data_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        let table_columns = sqlx::query("PRAGMA table_info(records)")
            .fetch_all(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;
        let column_names = table_columns
            .iter()
            .filter_map(|row| row.try_get::<String, _>("name").ok())
            .collect::<std::collections::BTreeSet<_>>();

        if !column_names.contains("data_json") {
            sqlx::query("ALTER TABLE records ADD COLUMN data_json TEXT NOT NULL DEFAULT '{}'")
                .execute(&self.pool)
                .await
                .map_err(|source| StorageError::Sqlx { source })?;
        }
        sqlx::query(
            "UPDATE records SET data_json = metadata_json WHERE data_json = '{}' OR data_json IS NULL",
        )
        .execute(&self.pool)
        .await
        .map_err(|source| StorageError::Sqlx { source })?;

        if !column_names.contains("updated_at") {
            sqlx::query("ALTER TABLE records ADD COLUMN updated_at TEXT")
                .execute(&self.pool)
                .await
                .map_err(|source| StorageError::Sqlx { source })?;
        }
        sqlx::query("UPDATE records SET updated_at = created_at WHERE updated_at IS NULL")
            .execute(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;

        if !column_names.contains("content_type") {
            sqlx::query(
                "ALTER TABLE records ADD COLUMN content_type TEXT NOT NULL DEFAULT 'application/octet-stream'",
            )
            .execute(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;
        }

        let collection_ids = self
            .schemas
            .read()
            .await
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for collection_id in collection_ids {
            self.ensure_collection_table(&collection_id).await?;
        }

        Ok(())
    }

    async fn apply_cascade_cleanup(
        &self,
        deleted_collection: &str,
        deleted_id: &str,
    ) -> Result<(), StorageError> {
        let cascades = self
            .schemas
            .read()
            .await
            .get(deleted_collection)
            .map(|schema| schema.cascade_remove_from.clone())
            .unwrap_or_default();
        if cascades.is_empty() {
            return Ok(());
        };

        for cascade in cascades {
            let (target_collection, field_path) = match cascade.rsplit_once('.') {
                Some(parts) => parts,
                None => continue,
            };
            if field_path.is_empty() {
                continue;
            }

            let rows = sqlx::query(
                r#"
                SELECT id, data_json, metadata_json
                FROM records
                WHERE collection_id = ?1
                "#,
            )
            .bind(target_collection)
            .fetch_all(&self.pool)
            .await
            .map_err(|source| StorageError::Sqlx { source })?;

            for row in rows {
                let integer_id: i64 = sqlx::Row::try_get(&row, "id")
                    .map_err(|source| StorageError::Sqlx { source })?;
                let data_json: Option<String> = sqlx::Row::try_get(&row, "data_json")
                    .ok()
                    .or_else(|| sqlx::Row::try_get(&row, "metadata_json").ok());
                let mut data: Value = data_json
                    .as_deref()
                    .and_then(|text| serde_json::from_str(text).ok())
                    .unwrap_or_else(|| json!({}));
                if remove_cascade_value(&mut data, field_path, deleted_id) {
                    let data_text = data.to_string();
                    sqlx::query(
                        r#"
                        UPDATE records
                        SET data_json = ?1,
                            metadata_json = ?1,
                            updated_at = CURRENT_TIMESTAMP
                        WHERE id = ?2
                        "#,
                    )
                    .bind(data_text)
                    .bind(integer_id)
                    .execute(&self.pool)
                    .await
                    .map_err(|source| StorageError::Sqlx { source })?;
                    self.sync_collection_table(target_collection, integer_id, &data)
                        .await?;
                }
            }
        }

        Ok(())
    }

    async fn ensure_collection_table(&self, collection_id: &str) -> Result<(), StorageError> {
        let mut column_sql = vec!["\"id\" TEXT PRIMARY KEY".to_string()];
        if let Some(schema) = self.schemas.read().await.get(collection_id) {
            for column in &schema.property_names {
                if column == "id" || column == "created_at" {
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

        if let Some(schema) = self.schemas.read().await.get(collection_id) {
            for column in &schema.property_names {
                if column == "id" || column == "created_at" {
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
        let schema_property_names = self
            .schemas
            .read()
            .await
            .get(collection_id)
            .map(|schema| schema.property_names.clone())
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
        let mut column_names = schema_property_names;
        if let Value::Object(object) = metadata {
            for key in object.keys() {
                if !column_names.iter().any(|column| column == key) {
                    column_names.push(key.clone());
                }
                let alter = format!(
                    "ALTER TABLE {} ADD COLUMN \"{}\" TEXT",
                    quoted_identifier(collection_id),
                    key.replace('"', "\"\"")
                );
                let _ = sqlx::query(&alter).execute(&self.pool).await;
            }
        }
        for column in &column_names {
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
                .map(|error| {
                    let instance_location = error.instance_path.to_string();
                    let field = instance_location.trim_start_matches('/').replace('/', ".");
                    let detail = error.to_string();
                    if field.is_empty() {
                        detail.replace("Required properties are not present:", "Missing field:")
                    } else {
                        format!("{field}: {detail}")
                    }
                })
                .collect::<Vec<_>>()
                .join("; ");

            StorageError::MetadataValidation { message }
        })
    }
}

fn merge_json_object(existing: &mut Map<String, Value>, update: &Map<String, Value>) {
    for (key, update_value) in update {
        match (existing.get_mut(key), update_value) {
            (Some(Value::Object(existing_object)), Value::Object(update_object)) => {
                merge_json_object(existing_object, update_object);
            }
            _ => {
                existing.insert(key.clone(), update_value.clone());
            }
        }
    }
}

fn remove_cascade_value(data: &mut Value, field_path: &str, deleted_id: &str) -> bool {
    let segments = field_path
        .split('.')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    if segments.is_empty() {
        return false;
    }

    let mut current = data;
    for segment in &segments[..segments.len() - 1] {
        let Value::Object(object) = current else {
            return false;
        };
        let Some(next) = object.get_mut(*segment) else {
            return false;
        };
        current = next;
    }

    let field = segments[segments.len() - 1];
    match current {
        Value::Object(object) => match object.get_mut(field) {
            Some(Value::Array(values)) => {
                let original_len = values.len();
                values.retain(|value| json_value_to_text(value) != deleted_id);
                original_len != values.len()
            }
            Some(value) if json_value_to_text(value) == deleted_id => {
                object.insert(field.to_string(), Value::Null);
                true
            }
            _ => false,
        },
        _ => false,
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
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use std::io;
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

    struct FailingReader;

    impl AsyncRead for FailingReader {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            _buf: &mut ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Err(io::Error::new(
                io::ErrorKind::Other,
                "scripted stream failure",
            )))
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
    async fn validation_errors_include_field_paths() {
        let tempdir = tempdir().expect("tempdir should be created");
        let mut schemas = HashMap::new();
        schemas.insert(
            "events".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {
                    "name": {"type":"string"},
                    "created_at": {"type":"string","format":"date-time"}
                },
                "required": ["name", "created_at"],
                "additionalProperties": true
            }))
            .expect("event schema should compile"),
        );
        let engine = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage engine should initialize");

        let error = engine
            .create_json_record("events", json!({"name":"Invalid event","created_at":""}))
            .await
            .expect_err("invalid date-time should fail");
        assert!(matches!(
            error,
            StorageError::MetadataValidation { ref message }
                if message.contains("created_at") && message.contains("date-time")
        ));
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

    fn engine_schema(file_upload: bool) -> Value {
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": {
                "id": { "type": "string" },
                "name": { "type": "string" },
                "count": { "type": "integer" },
                "active": { "type": "boolean" },
                "note": { "type": ["string", "null"] },
                "nested": { "type": "object" }
            },
            "required": ["name"],
            "additionalProperties": true,
            "x-file-upload": file_upload
        })
    }

    async fn test_engine(file_upload: bool) -> (tempfile::TempDir, StorageEngine) {
        let tempdir = tempdir().expect("tempdir should be created");
        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(engine_schema(file_upload))
                .expect("schema should compile"),
        );
        let engine = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage engine should initialize");
        (tempdir, engine)
    }

    #[test]
    fn schema_compilation_and_property_extraction_cover_success_and_failure() {
        let schema = engine_schema(false);
        let compiled = StorageEngine::collection_schema_from_value(schema)
            .expect("valid schema should compile");
        assert!(!compiled.file_upload);
        assert!(compiled.property_names.contains(&"name".to_string()));

        let invalid = StorageEngine::collection_schema_from_value(json!({
            "type": 123
        }));
        assert!(matches!(invalid, Err(StorageError::SchemaCompile { .. })));

        let cloud_shell_schema = StorageEngine::collection_schema_from_value(json!({
            "type": "object",
            "cloudShell": {"fileUpload": true},
            "properties": {}
        }))
        .expect("alternate file-upload schema should compile");
        assert!(cloud_shell_schema.file_upload);
    }

    #[tokio::test]
    async fn create_update_delete_synchronizes_numeric_metadata_ids() {
        let (_tempdir, engine) = test_engine(false).await;

        let created = engine
            .create_json_record(
                "objects",
                json!({
                    "id": "item-a",
                    "name": "Alpha",
                    "count": 7,
                    "active": true,
                    "note": null,
                    "nested": {"key": "value"}
                }),
            )
            .await
            .expect("record should create");
        assert_eq!(created["id"], "item-a");

        let numeric = created["id"].as_str().map(str::to_string).unwrap();
        assert_eq!(numeric, "item-a");
        assert_eq!(
            engine
                .get_record("objects", "item-a")
                .await
                .expect("lookup should work")
                .expect("metadata id should resolve")["name"],
            "Alpha"
        );

        let updated = engine
            .update_json_record(
                "objects",
                "item-a",
                json!({
                    "id": "item-a",
                    "name": "Beta",
                    "count": 9,
                    "active": false,
                    "note": "updated",
                    "nested": {"key": "new"}
                }),
            )
            .await
            .expect("update should succeed")
            .expect("record should exist");
        assert_eq!(updated["name"], "Beta");

        let records = engine
            .list_records("objects")
            .await
            .expect("list should succeed");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["name"], "Beta");

        assert!(engine
            .delete_json_record("objects", "item-a")
            .await
            .expect("delete should succeed"));
        assert!(!engine
            .delete_json_record("objects", "item-a")
            .await
            .expect("unknown delete should succeed"));
    }

    #[tokio::test]
    async fn collection_table_deduplicates_created_at_schema_column() {
        let tempdir = tempdir().expect("tempdir should be created");
        let mut schemas = HashMap::new();
        schemas.insert(
            "events".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Events",
                "type": "object",
                "properties": {
                    "id": {"type":"string"},
                    "name": {"type":"string"},
                    "created_at": {"type":"string"}
                },
                "required": ["name"],
                "additionalProperties": true
            }))
            .expect("event schema should compile"),
        );

        let engine = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("engine initialization should not duplicate created_at");
        engine
            .create_json_record(
                "events",
                json!({
                    "id":"event-a",
                    "name":"Startup",
                    "created_at":"2026-12-18T20:00:00Z"
                }),
            )
            .await
            .expect("record should create");

        let record = engine
            .get_record("events", "event-a")
            .await
            .expect("record lookup should succeed")
            .expect("record should exist");
        assert_eq!(record["created_at"], "2026-12-18T20:00:00Z");
    }

    #[tokio::test]
    async fn runtime_collection_schema_registration_is_immediately_available() {
        let (_tempdir, engine) = test_engine(false).await;
        engine
            .add_collection_schema(
                "generated",
                json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "title": "Generated",
                    "type": "object",
                    "properties": {
                        "name": {"type":"string"},
                        "api_url": {"type":"string"}
                    },
                    "required": ["name"],
                    "additionalProperties": true
                }),
            )
            .await
            .expect("runtime collection should register");

        let created = engine
            .create_json_record(
                "generated",
                json!({"name":"First generated item","api_url":"https://example.com/docs"}),
            )
            .await
            .expect("runtime collection should accept records");
        assert_eq!(created["name"], "First generated item");

        let records = engine
            .list_records("generated")
            .await
            .expect("runtime collection should be listable");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["api_url"], "https://example.com/docs");
    }

    #[tokio::test]
    async fn unknown_fields_and_cascade_cleanup_are_preserved() {
        let tempdir = tempdir().expect("tempdir should be created");
        let mut schemas = HashMap::new();
        schemas.insert(
            "tracks".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "name": {"type": "string"}
                },
                "required": ["name"],
                "additionalProperties": false,
                "x-cascade-remove-from": [
                    "playlists.trackIds",
                    "playlists.featuredTrackId"
                ]
            }))
            .expect("track schema should compile"),
        );
        schemas.insert(
            "playlists".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "name": {"type": "string"},
                    "trackIds": {"type": "array"},
                    "featuredTrackId": {"type": ["string", "null"]}
                },
                "required": ["name"],
                "additionalProperties": true
            }))
            .expect("playlist schema should compile"),
        );
        let engine = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage engine should initialize");

        engine
            .create_json_record(
                "tracks",
                json!({"id":"track-a","name":"Alpha","future":{"codec":"opus"}}),
            )
            .await
            .expect("track should create");
        engine
            .create_json_record(
                "playlists",
                json!({
                    "id":"playlist-a",
                    "name":"Favorites",
                    "trackIds":["track-a","track-b"],
                    "featuredTrackId":"track-a"
                }),
            )
            .await
            .expect("playlist should create");

        let updated = engine
            .update_json_record("tracks", "track-a", json!({"name":"Beta"}))
            .await
            .expect("update should succeed")
            .expect("track should exist");
        assert_eq!(updated["future"]["codec"], "opus");

        let (data_json,): (String,) =
            sqlx::query_as("SELECT data_json FROM records WHERE collection_id = 'tracks' LIMIT 1")
                .fetch_one(&engine.pool)
                .await
                .expect("data_json should exist");
        assert!(data_json.contains("opus"));

        assert!(engine
            .delete_json_record("tracks", "track-a")
            .await
            .expect("track should delete"));
        let playlist = engine
            .get_record("playlists", "playlist-a")
            .await
            .expect("playlist lookup should succeed")
            .expect("playlist should exist");
        assert_eq!(playlist["trackIds"], json!(["track-b"]));
        assert_eq!(playlist["featuredTrackId"], Value::Null);
    }

    #[tokio::test]
    async fn legacy_records_table_migrates_metadata_into_data_json() {
        let tempdir = tempdir().expect("tempdir should be created");
        let db_path = tempdir.path().join("legacy.db");
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&db_path)
                    .create_if_missing(true),
            )
            .await
            .expect("legacy database should open");

        sqlx::query(
            r#"
            CREATE TABLE records (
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
        .expect("legacy records table should create");
        sqlx::query(
            r#"
            INSERT INTO records (
                collection_id, metadata_json, payload_json,
                payload_path, bytes_written
            )
            VALUES (?1, ?2, ?3, NULL, 0)
            "#,
        )
        .bind("objects")
        .bind(r#"{"id":"legacy-a","name":"Legacy","future":{"codec":"flac","gain":-2}}"#)
        .bind(r#"{"stored":false,"bytes_written":0}"#)
        .execute(&pool)
        .await
        .expect("legacy record should insert");

        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(engine_schema(false))
                .expect("schema should compile"),
        );
        let engine = StorageEngine::new(pool, schemas, tempdir.path())
            .await
            .expect("legacy database should migrate");

        let record = engine
            .get_record("objects", "legacy-a")
            .await
            .expect("migrated record lookup should succeed")
            .expect("migrated record should exist");
        assert_eq!(record["name"], "Legacy");
        assert_eq!(record["future"]["codec"], "flac");
        assert_eq!(record["future"]["gain"], -2);

        let (data_json, metadata_json, updated_at, content_type): (String, String, String, String) =
            sqlx::query_as(
                r#"
            SELECT data_json, metadata_json, updated_at, content_type
            FROM records
            WHERE collection_id = 'objects'
            "#,
            )
            .fetch_one(&engine.pool)
            .await
            .expect("migrated columns should be readable");
        assert_eq!(data_json, metadata_json);
        assert!(!updated_at.is_empty());
        assert_eq!(content_type, "application/octet-stream");
    }

    #[tokio::test]
    async fn partial_put_preserves_unknown_fields_and_explicit_nulls() {
        let (_tempdir, engine) = test_engine(false).await;
        engine
            .create_json_record(
                "objects",
                json!({
                    "id":"partial-a",
                    "name":"Before",
                    "future":{
                        "versions":[1,2,3],
                        "enabled":true
                    },
                    "untouched":"preserved"
                }),
            )
            .await
            .expect("record should create");

        let updated = engine
            .update_json_record("objects", "partial-a", json!({"name":"After"}))
            .await
            .expect("partial update should succeed")
            .expect("record should exist");
        assert_eq!(updated["future"]["versions"], json!([1, 2, 3]));
        assert_eq!(updated["future"]["enabled"], true);
        assert_eq!(updated["untouched"], "preserved");

        let null_updated = engine
            .update_json_record("objects", "partial-a", json!({"future":{"enabled":null}}))
            .await
            .expect("nested null update should succeed")
            .expect("record should exist");
        assert_eq!(null_updated["future"]["enabled"], Value::Null);
        assert_eq!(null_updated["future"]["versions"], json!([1, 2, 3]));
    }

    #[tokio::test]
    async fn separate_storage_engines_share_file_database() {
        let tempdir = tempdir().expect("tempdir should be created");
        let db_path = tempdir.path().join(".cloud-shell/state.db");
        std::fs::create_dir_all(db_path.parent().unwrap())
            .expect("database directory should exist");

        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(engine_schema(false))
                .expect("schema should compile"),
        );

        let pool_a = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&db_path)
                    .create_if_missing(true),
            )
            .await
            .expect("first database pool should open");
        let engine_a = StorageEngine::new(pool_a, schemas, tempdir.path().join("storage-a"))
            .await
            .expect("first storage engine should initialize");

        engine_a
            .create_json_record(
                "objects",
                json!({"id":"shared-a","name":"Shared","future":{"visible":true}}),
            )
            .await
            .expect("record should write through first engine");

        let pool_b = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&db_path)
                    .create_if_missing(true),
            )
            .await
            .expect("second database pool should open");
        let mut schemas_b = HashMap::new();
        schemas_b.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(engine_schema(false))
                .expect("second schema should compile"),
        );
        let engine_b = StorageEngine::new(pool_b, schemas_b, tempdir.path().join("storage-b"))
            .await
            .expect("second storage engine should initialize");

        let record = engine_b
            .get_record("objects", "shared-a")
            .await
            .expect("second engine lookup should succeed")
            .expect("shared record should exist");
        assert_eq!(record["name"], "Shared");
        assert_eq!(record["future"]["visible"], true);

        let updated = engine_b
            .update_json_record("objects", "shared-a", json!({"name":"Updated"}))
            .await
            .expect("second engine update should succeed")
            .expect("shared record should exist");
        assert_eq!(updated["future"]["visible"], true);

        let visible = engine_a
            .get_record("objects", "shared-a")
            .await
            .expect("first engine lookup should succeed")
            .expect("updated shared record should exist");
        assert_eq!(visible["name"], "Updated");
    }

    #[tokio::test]
    async fn collection_table_rows_support_crud_without_records_rows() {
        let (_tempdir, engine) = test_engine(false).await;
        sqlx::query(
            r#"
            INSERT INTO objects (id, name, created_at)
            VALUES (?1, ?2, CURRENT_TIMESTAMP)
            "#,
        )
        .bind("seeded-a")
        .bind("Seeded")
        .execute(&engine.pool)
        .await
        .expect("seeded collection row should insert");
        let (table_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM objects")
            .fetch_one(&engine.pool)
            .await
            .expect("seeded collection table should be readable");
        assert_eq!(table_count, 1);
        let fallback = engine
            .get_collection_table_record("objects", "seeded-a")
            .await
            .expect("fallback table lookup helper should succeed");
        assert!(fallback.is_some());

        let record = engine
            .get_record("objects", "seeded-a")
            .await
            .expect("fallback lookup should succeed")
            .expect("seeded record should exist");
        assert_eq!(record["name"], "Seeded");

        let updated = engine
            .update_json_record("objects", "seeded-a", json!({"name":"Updated Seed"}))
            .await
            .expect("fallback update should succeed")
            .expect("seeded record should exist");
        assert_eq!(updated["name"], "Updated Seed");

        assert!(engine
            .delete_json_record("objects", "seeded-a")
            .await
            .expect("fallback delete should succeed"));
        assert!(engine
            .get_record("objects", "seeded-a")
            .await
            .expect("fallback lookup after delete should succeed")
            .is_none());
    }

    #[tokio::test]
    async fn unknown_collection_and_invalid_metadata_return_storage_errors() {
        let (_tempdir, engine) = test_engine(false).await;

        let error = engine
            .create_json_record("missing", json!({"name": "Unknown"}))
            .await
            .expect_err("unknown collection should fail");
        assert!(matches!(error, StorageError::MissingSchema { .. }));

        let error = engine
            .create_json_record("objects", json!({"unexpected": true}))
            .await
            .expect_err("required name should fail");
        assert!(matches!(error, StorageError::MetadataValidation { .. }));

        assert_eq!(
            engine
                .get_record("objects", "999")
                .await
                .expect("lookup should succeed"),
            None
        );
    }

    #[tokio::test]
    async fn payload_replace_delete_and_record_delete_cleanup_work() {
        let (_tempdir, engine) = test_engine(true).await;
        let created = engine
            .create_json_record("objects", json!({"id": "file-a", "name": "File"}))
            .await
            .expect("record should create");
        assert_eq!(created["id"], "file-a");

        let first = engine
            .replace_payload("objects", "file-a", b"first")
            .await
            .expect("first payload should replace")
            .expect("record should exist");
        assert_eq!(std::fs::read(&first.1).unwrap(), b"first");

        let second = engine
            .replace_payload("objects", "file-a", b"second")
            .await
            .expect("second payload should replace")
            .expect("record should exist");
        assert!(!first.1.exists());
        assert_eq!(std::fs::read(&second.1).unwrap(), b"second");

        assert!(engine
            .delete_payload("objects", "file-a")
            .await
            .expect("payload delete should succeed"));
        assert!(!second.1.exists());
        assert!(engine
            .get_record("objects", "file-a")
            .await
            .expect("metadata lookup should succeed")
            .is_some());

        assert!(engine
            .delete_json_record("objects", "file-a")
            .await
            .expect("record delete should succeed"));
        assert!(!engine
            .delete_payload("objects", "file-a")
            .await
            .expect("missing payload delete should succeed"));
    }

    #[tokio::test]
    async fn stream_and_payload_write_failures_clean_up_files() {
        let (_tempdir, engine) = test_engine(true).await;
        engine
            .create_json_record("objects", json!({"id": "stream-a", "name": "Stream"}))
            .await
            .expect("record should create");

        let stream_error = engine
            .store_record("objects", json!({"name": "Broken"}), FailingReader)
            .await
            .expect_err("stream failure should fail");
        assert!(matches!(stream_error, StorageError::Io { .. }));

        let objects_dir = _tempdir.path().join("objects");
        if objects_dir.exists() {
            assert_eq!(
                std::fs::read_dir(objects_dir)
                    .unwrap()
                    .collect::<Vec<_>>()
                    .len(),
                0
            );
        }

        let tempdir = tempdir().expect("tempdir should create");
        let blocked_storage = tempdir.path().join("blocked-storage");
        std::fs::write(&blocked_storage, "not a directory").unwrap();
        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(engine_schema(true)).unwrap(),
        );
        let blocked_engine = StorageEngine::in_memory(schemas, &blocked_storage)
            .await
            .expect("engine should initialize");

        let error = blocked_engine
            .store_record("objects", json!({"name": "Blocked"}), repeat(0_u8).take(1))
            .await
            .expect_err("payload path failure should fail");
        assert!(matches!(error, StorageError::Io { .. }));
    }

    #[tokio::test]
    async fn database_insert_and_update_failures_are_storage_errors() {
        let (_tempdir, engine) = test_engine(false).await;
        sqlx::query(
            "CREATE TRIGGER reject_inserts BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT, 'reject insert'); END",
        )
        .execute(&engine.pool)
        .await
        .unwrap();

        let error = engine
            .create_json_record("objects", json!({"name": "Blocked"}))
            .await
            .expect_err("insert trigger should fail");
        assert!(matches!(error, StorageError::Sqlx { .. }));

        sqlx::query("DROP TRIGGER reject_inserts")
            .execute(&engine.pool)
            .await
            .unwrap();
        let created = engine
            .create_json_record("objects", json!({"id": "update-a", "name": "Before"}))
            .await
            .unwrap();
        assert_eq!(created["name"], "Before");

        sqlx::query(
            "CREATE TRIGGER reject_updates BEFORE UPDATE ON records BEGIN SELECT RAISE(ABORT, 'reject update'); END",
        )
        .execute(&engine.pool)
        .await
        .unwrap();

        let error = engine
            .update_json_record(
                "objects",
                "update-a",
                json!({"id": "update-a", "name": "After"}),
            )
            .await
            .expect_err("update trigger should fail");
        assert!(matches!(error, StorageError::Sqlx { .. }));

        let unchanged = engine
            .get_record("objects", "update-a")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(unchanged["name"], "Before");
    }
}

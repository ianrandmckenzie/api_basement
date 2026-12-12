use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::extract::{Multipart, Path as AxumPath, Request, State};
use axum::http::{Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put, MethodRouter};
use axum::{middleware, Json, Router};
use serde_json::{json, Map, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row, SqlitePool, TypeInfo};
use thiserror::Error;

use crate::auth::{AuthError, AuthManager};
use crate::config::{AppConfig, CustomEndpoint};
use crate::storage::{CollectionSchema, StorageEngine, StorageError};
use crate::tunnel::{TunnelBackendSelection, TunnelConfig};

#[derive(Clone)]
struct ServerState {
    storage: StorageEngine,
    allowed_collections: Arc<BTreeSet<String>>,
    auth: AuthManager,
}

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("failed to read schema at {path}: {source}")]
    ReadSchema {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse schema at {path}: {source}")]
    ParseSchema {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to build sqlite pool: {source}")]
    SqlitePool {
        #[source]
        source: sqlx::Error,
    },
    #[error("authentication secret error: {source}")]
    Auth {
        #[source]
        source: AuthError,
    },
    #[error("http server error: {0}")]
    Http(#[from] std::io::Error),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("invalid custom endpoint method '{method}'")]
    InvalidMethod { method: String },
}

pub async fn run(config: AppConfig, config_dir: Option<&std::path::Path>, bind: SocketAddr) -> Result<(), ServerError> {
    let auth = AuthManager::load_or_create(config_dir)
        .map_err(|source| ServerError::Auth { source })?;

    let schemas = load_collection_schemas(&config, config_dir)?;
    let db_path = database_path(config_dir);
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent).map_err(ServerError::Http)?;
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&db_path)
                .create_if_missing(true),
        )
        .await
        .map_err(|source| ServerError::SqlitePool { source })?;

    let storage = StorageEngine::new(pool, schemas, storage_directory(config_dir)).await?;

    seed_demo_data(storage.pool(), &config).await?;

    let tunnel = crate::tunnel::spawn(
        TunnelBackendSelection::from_config(&config),
        TunnelConfig::from_bind(bind, config.tunnel_domain(), config.tunnel_subdomain()),
    );
    let _tunnel_guard = tunnel;

    let router = build_router(&config, storage, auth)?;
    let listener = tokio::net::TcpListener::bind(bind).await?;
    println!("HTTP server listening on http://{bind}");
    axum::serve(listener, router).await?;

    Ok(())
}

pub fn build_router(
    config: &AppConfig,
    storage: StorageEngine,
    auth: AuthManager,
) -> Result<Router, ServerError> {
    let allowed_collections = config
        .schema_paths
        .iter()
        .filter_map(|path| collection_name_from_schema_path(path))
        .collect::<BTreeSet<_>>();

    let state = ServerState {
        storage,
        allowed_collections: Arc::new(allowed_collections),
        auth,
    };

    let mut router = Router::new()
        .route("/", get(root_handler))
        .route("/api/v1/{collection}", get(collection_handler))
        .route("/api/v1/{collection}", post(upload_collection_handler))
        .route("/api/v1/{collection}", put(collection_handler))
        .route("/api/v1/{collection}", delete(collection_handler))
        .with_state(state.clone());

    for endpoint in &config.custom_endpoints {
        let method_router = method_router_for(endpoint)?;
        router = router.route(&endpoint.path, method_router).with_state(state.clone());
    }

    Ok(router
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .with_state(state))
}

async fn root_handler() -> impl IntoResponse {
    Json(json!({"status": "ok"}))
}

async fn auth_middleware(
    State(state): State<ServerState>,
    request: Request,
    next: middleware::Next,
) -> impl IntoResponse {
    let authorization = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    if let Err(error) = state.auth.verify_bearer(authorization) {
        let status = match error {
            AuthError::InvalidBearer | AuthError::InvalidToken => StatusCode::UNAUTHORIZED,
            AuthError::ReadSecret { .. } | AuthError::WriteSecret { .. } => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };

        return (status, Json(json!({"error": error.to_string()}))).into_response();
    }

    next.run(request).await
}

async fn collection_handler(
    State(state): State<ServerState>,
    AxumPath(collection): AxumPath<String>,
    method: Method,
) -> impl IntoResponse {
    if !state.allowed_collections.contains(&collection) {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "unknown collection"}))).into_response();
    }

    match method {
        Method::GET => match sqlx::query(&format!(
            "SELECT * FROM {} ORDER BY id ASC",
            quoted_identifier(&collection)
        ))
            .fetch_all(state.storage.pool())
            .await
        {
            Ok(rows) => Json(json!(rows_to_json(rows))).into_response(),
            Err(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": error.to_string()})),
            )
                .into_response(),
        },
        Method::POST => Json(json!({"collection": collection, "method": "POST"})).into_response(),
        Method::PUT => Json(json!({"collection": collection, "method": "PUT"})).into_response(),
        Method::DELETE => Json(json!({"collection": collection, "method": "DELETE"})).into_response(),
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

async fn upload_collection_handler(
    State(state): State<ServerState>,
    AxumPath(collection): AxumPath<String>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    if !state.allowed_collections.contains(&collection) {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "unknown collection"}))).into_response();
    }

    let mut metadata = None;
    let mut payload_bytes = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name() {
            Some("metadata") => match field.text().await {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(value) => metadata = Some(value),
                    Err(error) => {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error": format!("invalid metadata: {error}")})),
                        )
                            .into_response();
                    }
                },
                Err(error) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": format!("invalid metadata field: {error}")})),
                    )
                        .into_response();
                }
            },
            Some("file") | Some("payload") | Some("image") => match field.bytes().await {
                Ok(bytes) => payload_bytes = Some(bytes.to_vec()),
                Err(error) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": format!("invalid file field: {error}")})),
                    )
                        .into_response();
                }
            },
            _ => {}
        }
    }

    let metadata = match metadata {
        Some(value) => value,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "missing metadata field"})),
            )
                .into_response();
        }
    };

    let payload_bytes = match payload_bytes {
        Some(bytes) => bytes,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "missing file field"})),
            )
                .into_response();
        }
    };

    match state
        .storage
        .store_record(&collection, metadata, VecAsyncReader::new(payload_bytes))
        .await
    {
        Ok(record) => Json(json!({
            "id": record.id,
            "bytes_written": record.bytes_written,
            "payload_path": record.payload_path.map(|path| path.to_string_lossy().to_string()),
        }))
        .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": error.to_string()})),
        )
            .into_response(),
    }
}

fn method_router_for(endpoint: &CustomEndpoint) -> Result<MethodRouter<ServerState>, ServerError> {
    let method = endpoint.method.to_ascii_uppercase();
    let endpoint_path = endpoint.path.clone();
    let sql_query = endpoint.sql_query.clone();

    let handler = move |State(state): State<ServerState>| {
        let sql_query = sql_query.clone();
        async move {
            match sqlx::query(&sql_query).fetch_all(state.storage.pool()).await {
                Ok(rows) => Json(json!(rows_to_json(rows))).into_response(),
                Err(error) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            }
        }
    };

    match method.as_str() {
        "GET" => Ok(get(handler)),
        "POST" => Ok(post(handler)),
        "PUT" => Ok(put(handler)),
        "DELETE" => Ok(delete(handler)),
        _ => Err(ServerError::InvalidMethod {
            method: endpoint_path,
        }),
    }
}

fn rows_to_json(rows: Vec<sqlx::sqlite::SqliteRow>) -> Vec<Value> {
    let mut output = Vec::with_capacity(rows.len());

    for row in rows {
        let mut object = Map::new();

        for (index, column) in row.columns().iter().enumerate() {
            object.insert(column.name().to_string(), cell_to_json(&row, index));
        }

        output.push(Value::Object(object));
    }

    output
}

fn cell_to_json(row: &sqlx::sqlite::SqliteRow, index: usize) -> Value {
    if let Ok(value) = row.try_get::<Option<String>, _>(index) {
        return value.map(Value::String).unwrap_or(Value::Null);
    }

    if let Ok(value) = row.try_get::<Option<i64>, _>(index) {
        return value.map(Value::from).unwrap_or(Value::Null);
    }

    if let Ok(value) = row.try_get::<Option<f64>, _>(index) {
        return value.map(Value::from).unwrap_or(Value::Null);
    }

    if let Ok(value) = row.try_get::<Option<bool>, _>(index) {
        return value.map(Value::from).unwrap_or(Value::Null);
    }

    Value::String(format!("{}", row.columns()[index].type_info().name()))
}

async fn seed_demo_data(pool: &SqlitePool, config: &AppConfig) -> Result<(), ServerError> {
    let mut table_names = config
        .schema_paths
        .iter()
        .filter_map(|path| collection_name_from_schema_path(path))
        .collect::<BTreeSet<_>>();
    table_names.insert("objects".to_string());

    for table_name in table_names {
        let table_name_sql = quoted_identifier(&table_name);
        sqlx::query(&format!(
            r#"
            CREATE TABLE IF NOT EXISTS {table_name_sql} (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )
            "#
        ))
        .execute(pool)
        .await
        .map_err(|source| ServerError::SqlitePool { source })?;

        let existing_count: (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {table_name_sql}"))
            .fetch_one(pool)
            .await
            .map_err(|source| ServerError::SqlitePool { source })?;

        if existing_count.0 == 0 {
            sqlx::query(&format!("INSERT INTO {table_name_sql} (id, name) VALUES (?1, ?2)"))
                .bind(1_i64)
                .bind("Recent Object")
                .execute(pool)
                .await
                .map_err(|source| ServerError::SqlitePool { source })?;
        }
    }

    Ok(())
}

fn load_collection_schemas(
    config: &AppConfig,
    config_dir: Option<&Path>,
) -> Result<HashMap<String, CollectionSchema>, ServerError> {
    let mut schemas = HashMap::new();

    for schema_path in &config.schema_paths {
        let resolved_path = resolve_config_path(config_dir, schema_path);
        let contents = fs::read_to_string(&resolved_path).map_err(|source| ServerError::ReadSchema {
            path: resolved_path.clone(),
            source,
        })?;

        let mut schema_json: Value = serde_json::from_str(&contents).map_err(|source| {
            ServerError::ParseSchema {
                path: resolved_path.clone(),
                source,
            }
        })?;

        if let Value::Object(map) = &mut schema_json {
            map.entry("x-file-upload".to_string())
                .or_insert(Value::Bool(true));
        }

        let collection_name = collection_name_from_schema_path(schema_path).ok_or_else(|| ServerError::ReadSchema {
            path: resolved_path.clone(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "schema file name must have a stem"),
        })?;

        let schema = StorageEngine::collection_schema_from_value(schema_json)?;
        schemas.insert(collection_name, schema);
    }

    Ok(schemas)
}

fn storage_directory(config_dir: Option<&Path>) -> PathBuf {
    resolve_config_path(config_dir, Path::new(".cloud-shell/storage"))
}

fn collection_name_from_schema_path(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    Some(stem.strip_suffix(".schema").unwrap_or(stem).to_string())
}

fn database_path(config_dir: Option<&Path>) -> PathBuf {
    resolve_config_path(config_dir, Path::new(".cloud-shell/state.db"))
}

fn resolve_config_path(config_dir: Option<&Path>, path: &Path) -> PathBuf {
    match config_dir {
        Some(base) if path.is_relative() => base.join(path),
        _ => path.to_path_buf(),
    }
}

struct VecAsyncReader {
    bytes: Vec<u8>,
    position: usize,
}

impl VecAsyncReader {
    fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, position: 0 }
    }
}

impl tokio::io::AsyncRead for VecAsyncReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.position >= self.bytes.len() {
            return Poll::Ready(Ok(()));
        }

        let remaining = self.bytes.len() - self.position;
        let to_copy = remaining.min(buf.remaining());
        let end = self.position + to_copy;
        buf.put_slice(&self.bytes[self.position..end]);
        self.position = end;
        Poll::Ready(Ok(()))
    }
}

fn quoted_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;
    use std::path::Path;
    use tempfile::tempdir;

    fn test_auth_manager() -> AuthManager {
        let config_dir = Path::new("/tmp/api_basement-test");
        AuthManager::load_or_create(Some(config_dir)).expect("auth manager should initialize")
    }

    async fn test_storage_engine() -> StorageEngine {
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

        StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage engine should initialize")
    }

    #[tokio::test]
    async fn custom_endpoint_returns_rows_from_sqlite() {
        let config = AppConfig {
            branding: crate::config::Branding {
                name: "api_basement".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec!["schemas/tracks.schema.json".into()],
            custom_endpoints: vec![CustomEndpoint {
                method: "GET".to_string(),
                path: "/api/v1/tracks/recent".to_string(),
                sql_query: "SELECT id, name, created_at FROM tracks ORDER BY created_at DESC LIMIT 10;".to_string(),
            }],
            tunnel: Default::default(),
        };

        let storage = test_storage_engine().await;

        seed_demo_data(storage.pool(), &config).await.expect("demo db should seed");

        let router = build_router(&config, storage, test_auth_manager()).expect("router should build");
        let unauthenticated_router = router.clone();
        let response = unauthenticated_router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/tracks/recent")
                    .header(axum::http::header::AUTHORIZATION, "Bearer invalid.token.value")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let token = test_auth_manager().sign_setup_token(&config);
        assert!(token.starts_with("cloud-shell://pair?token="));

        let bearer_token = token
            .split_once("token=")
            .map(|(_, value)| value.to_string())
            .expect("setup token should contain bearer jwt");

        let authenticated_request = Request::builder()
            .method(Method::GET)
            .uri("/api/v1/tracks/recent")
            .header(axum::http::header::AUTHORIZATION, format!("Bearer {bearer_token}"))
            .body(Body::empty())
            .expect("request should build");

        let authenticated_response = router
            .oneshot(authenticated_request)
            .await
            .expect("request should succeed");

        assert_eq!(authenticated_response.status(), StatusCode::OK);

        let body = axum::body::to_bytes(authenticated_response.into_body(), usize::MAX)
            .await
            .expect("response body should be readable");
        let parsed: Value = serde_json::from_slice(&body).expect("body should be valid json");

        assert!(parsed.as_array().expect("json array").len() >= 1);
        assert_eq!(parsed[0]["name"], "Recent Object");
    }
}

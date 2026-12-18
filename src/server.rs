use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::extract::{FromRequest, Multipart, Path as AxumPath, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put, MethodRouter};
use axum::{middleware, Json, Router};
use serde_json::{json, Map, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row, SqlitePool, TypeInfo};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;
use tower_http::cors::{AllowOrigin, CorsLayer};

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

pub async fn run(
    config: AppConfig,
    config_dir: Option<&std::path::Path>,
    bind: SocketAddr,
) -> Result<(), ServerError> {
    let auth =
        AuthManager::load_or_create(config_dir).map_err(|source| ServerError::Auth { source })?;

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
        .route("/api/health", get(health_handler))
        .route(
            "/api/v1/{collection}",
            get(collection_list_handler).post(collection_create_handler),
        )
        .route(
            "/api/v1/{collection}/{id}",
            get(collection_item_handler)
                .put(collection_item_handler)
                .delete(collection_item_handler),
        )
        .route(
            "/api/v1/{collection}/{id}/file",
            get(collection_file_handler)
                .put(collection_file_handler)
                .delete(collection_file_handler),
        )
        .route(
            "/api/v1/{collection}/{id}/artwork",
            get(collection_file_handler)
                .put(collection_file_handler)
                .delete(collection_file_handler),
        )
        .route(
            "/api/tracks",
            get(tracks_alias_handler).post(tracks_alias_create_handler),
        )
        .route(
            "/api/playlists",
            get(playlists_alias_handler).post(playlists_alias_create_handler),
        )
        .route(
            "/api/media",
            get(media_alias_handler).post(media_alias_create_handler),
        )
        .route(
            "/api/tracks/{id}",
            get(tracks_alias_item_handler)
                .put(tracks_alias_item_handler)
                .delete(tracks_alias_item_handler),
        )
        .route(
            "/api/playlists/{id}",
            get(playlists_alias_item_handler)
                .put(playlists_alias_item_handler)
                .delete(playlists_alias_item_handler),
        )
        .route(
            "/api/media/{id}",
            get(media_alias_item_handler)
                .put(media_alias_item_handler)
                .delete(media_alias_item_handler),
        )
        .route(
            "/api/tracks/{id}/file",
            get(tracks_alias_file_handler)
                .put(tracks_alias_file_handler)
                .delete(tracks_alias_file_handler),
        )
        .route(
            "/api/media/{id}/file",
            get(media_alias_file_handler)
                .put(media_alias_file_handler)
                .delete(media_alias_file_handler),
        )
        .route(
            "/api/tracks/{id}/artwork",
            get(tracks_alias_file_handler)
                .put(tracks_alias_file_handler)
                .delete(tracks_alias_file_handler),
        )
        .route(
            "/api/media/{id}/artwork",
            get(media_alias_file_handler)
                .put(media_alias_file_handler)
                .delete(media_alias_file_handler),
        )
        .route("/sdk/client.js", get(client_sdk_handler))
        .with_state(state.clone());

    for endpoint in &config.custom_endpoints {
        let method_router = method_router_for(endpoint)?;
        router = router
            .route(&endpoint.path, method_router)
            .with_state(state.clone());
    }

    let cors = cors_layer(&config.cors_origins);

    Ok(router
        .layer(cors)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state))
}

async fn root_handler() -> impl IntoResponse {
    Json(json!({"status": "ok"}))
}

async fn health_handler() -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "service": "api_basement",
    }))
}

async fn client_sdk_handler() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        r#"const createBasementClient = ({url, token}) => {
  const headers = {"Content-Type":"application/json"};
  if (token) headers.Authorization = `Bearer ${token}`;
  const collection = (name) => ({
    list: () => fetch(`${url}/api/v1/${name}`, {headers}).then(r => r.json()),
    get: (id) => fetch(`${url}/api/v1/${name}/${encodeURIComponent(id)}`, {headers}).then(r => r.json()),
    create: (data) => fetch(`${url}/api/v1/${name}`, {method:"POST", headers, body:JSON.stringify(data)}).then(r => r.json()),
    update: (id, data) => fetch(`${url}/api/v1/${name}/${encodeURIComponent(id)}`, {method:"PUT", headers, body:JSON.stringify(data)}).then(r => r.json()),
    remove: (id) => fetch(`${url}/api/v1/${name}/${encodeURIComponent(id)}`, {method:"DELETE", headers})
  });
  return {collection};
};
if (typeof window !== "undefined") window.createBasementClient = createBasementClient;
"#,
    )
}

fn cors_layer(origins: &[String]) -> CorsLayer {
    let cors = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::RANGE,
        ]);

    if origins.iter().any(|origin| origin.trim() == "*") {
        return cors.allow_origin(tower_http::cors::Any);
    }

    let mut allowed_origins = Vec::new();
    for origin in origins {
        if let Ok(value) = origin.parse() {
            allowed_origins.push(value);
        }
    }
    if allowed_origins.is_empty() {
        for origin in [
            "http://localhost:3000",
            "http://127.0.0.1:3000",
            "http://localhost:5173",
            "http://127.0.0.1:5173",
            "tauri://localhost",
            "http://tauri.localhost",
        ] {
            if let Ok(value) = origin.parse() {
                allowed_origins.push(value);
            }
        }
    }

    cors.allow_origin(AllowOrigin::list(allowed_origins))
}

async fn auth_middleware(
    State(state): State<ServerState>,
    request: Request,
    next: middleware::Next,
) -> impl IntoResponse {
    if request.method() == Method::OPTIONS
        || matches!(request.uri().path(), "/" | "/api/health" | "/sdk/client.js")
    {
        return next.run(request).await;
    }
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

async fn collection_list_handler(
    State(state): State<ServerState>,
    AxumPath(collection): AxumPath<String>,
) -> impl IntoResponse {
    if !state.allowed_collections.contains(&collection) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown collection"})),
        )
            .into_response();
    }

    match state.storage.list_records(&collection).await {
        Ok(records) => (StatusCode::OK, Json(records)).into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": error.to_string()})),
        )
            .into_response(),
    }
}

async fn collection_create_handler(
    State(state): State<ServerState>,
    AxumPath(collection): AxumPath<String>,
    request: Request,
) -> impl IntoResponse {
    if !state.allowed_collections.contains(&collection) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown collection"})),
        )
            .into_response();
    }

    let is_multipart = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            value
                .to_ascii_lowercase()
                .starts_with("multipart/form-data")
        })
        .unwrap_or(false);

    if is_multipart {
        let mut multipart = match Multipart::from_request(request, &()).await {
            Ok(multipart) => multipart,
            Err(error) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response();
            }
        };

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

        let Some(metadata) = metadata else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "missing metadata field"})),
            )
                .into_response();
        };
        let Some(payload_bytes) = payload_bytes else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "missing file field"})),
            )
                .into_response();
        };

        return match state
            .storage
            .store_record(&collection, metadata, VecAsyncReader::new(payload_bytes))
            .await
        {
            Ok(record) => (
                StatusCode::CREATED,
                Json(json!({
                    "id": record.id,
                    "bytes_written": record.bytes_written,
                    "payload_path": record.payload_path.map(|path| path.to_string_lossy().to_string()),
                })),
            )
                .into_response(),
            Err(error) => (
                match_storage_error(&error),
                Json(json!({"error": error.to_string()})),
            )
                .into_response(),
        };
    }

    let body = match axum::body::to_bytes(request.into_body(), 64 * 1024 * 1024).await {
        Ok(body) => body,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": error.to_string()})),
            )
                .into_response();
        }
    };
    let metadata = match serde_json::from_slice::<Value>(&body) {
        Ok(value) => value,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("invalid JSON body: {error}")})),
            )
                .into_response();
        }
    };

    match state
        .storage
        .create_json_record(&collection, metadata)
        .await
    {
        Ok(record) => (StatusCode::CREATED, Json(record)).into_response(),
        Err(error) => (
            match_storage_error(&error),
            Json(json!({"error": error.to_string()})),
        )
            .into_response(),
    }
}

async fn collection_item_handler(
    State(state): State<ServerState>,
    AxumPath((collection, id)): AxumPath<(String, String)>,
    request: Request,
) -> impl IntoResponse {
    if !state.allowed_collections.contains(&collection) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown collection"})),
        )
            .into_response();
    }

    match *request.method() {
        Method::GET => match state.storage.get_record(&collection, &id).await {
            Ok(Some(record)) => (StatusCode::OK, Json(record)).into_response(),
            Ok(None) => (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "record not found"})),
            )
                .into_response(),
            Err(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": error.to_string()})),
            )
                .into_response(),
        },
        Method::PUT => {
            let body = match axum::body::to_bytes(request.into_body(), 64 * 1024 * 1024).await {
                Ok(body) => body,
                Err(error) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response();
                }
            };
            let metadata = match serde_json::from_slice::<Value>(&body) {
                Ok(value) => value,
                Err(error) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": format!("invalid JSON body: {error}")})),
                    )
                        .into_response();
                }
            };
            match state
                .storage
                .update_json_record(&collection, &id, metadata)
                .await
            {
                Ok(Some(record)) => (StatusCode::OK, Json(record)).into_response(),
                Ok(None) => (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "record not found"})),
                )
                    .into_response(),
                Err(error) => (
                    match_storage_error(&error),
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            }
        }
        Method::DELETE => match state.storage.delete_json_record(&collection, &id).await {
            Ok(true) => StatusCode::NO_CONTENT.into_response(),
            Ok(false) => (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "record not found"})),
            )
                .into_response(),
            Err(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": error.to_string()})),
            )
                .into_response(),
        },
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

async fn collection_file_handler(
    State(state): State<ServerState>,
    AxumPath((collection, id)): AxumPath<(String, String)>,
    request: Request,
) -> impl IntoResponse {
    if !state.allowed_collections.contains(&collection) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown collection"})),
        )
            .into_response();
    }

    match *request.method() {
        Method::GET => {
            let found = match state
                .storage
                .get_record_with_payload(&collection, &id)
                .await
            {
                Ok(found) => found,
                Err(error) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response();
                }
            };
            let Some((_, _, Some(path), bytes_written)) = found else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "file not found"})),
                )
                    .into_response();
            };

            let mut file = match tokio::fs::File::open(&path).await {
                Ok(file) => file,
                Err(error) => {
                    return (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error": format!("file unavailable: {error}")})),
                    )
                        .into_response();
                }
            };

            let range = request
                .headers()
                .get(header::RANGE)
                .and_then(|value| value.to_str().ok());
            if bytes_written == 0 {
                let mut headers = HeaderMap::new();
                headers.insert(
                    header::ACCEPT_RANGES,
                    "bytes".parse().expect("static range header"),
                );
                headers.insert(
                    header::CONTENT_TYPE,
                    "application/octet-stream"
                        .parse()
                        .expect("static content type"),
                );
                headers.insert(header::CONTENT_LENGTH, "0".parse().expect("length header"));
                return (StatusCode::OK, headers, axum::body::Body::empty()).into_response();
            }
            let (start, end, status) = match parse_range(range, bytes_written as u64) {
                Ok(range) => (range.0, range.1, StatusCode::PARTIAL_CONTENT),
                Err(None) => (
                    0,
                    bytes_written.saturating_sub(1).max(0) as u64,
                    StatusCode::OK,
                ),
                Err(Some(response)) => return response,
            };

            if let Err(error) = file.seek(std::io::SeekFrom::Start(start)).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response();
            }
            let length = end.saturating_sub(start).saturating_add(1);
            let stream = ReaderStream::new(file.take(length));

            let mut headers = HeaderMap::new();
            headers.insert(
                header::ACCEPT_RANGES,
                "bytes".parse().expect("static range header"),
            );
            headers.insert(
                header::CONTENT_TYPE,
                "application/octet-stream"
                    .parse()
                    .expect("static content type"),
            );
            headers.insert(
                header::CONTENT_LENGTH,
                length.to_string().parse().expect("length header"),
            );
            if status == StatusCode::PARTIAL_CONTENT {
                headers.insert(
                    header::CONTENT_RANGE,
                    format!("bytes {start}-{end}/{}", bytes_written)
                        .parse()
                        .expect("content-range header"),
                );
            }

            (status, headers, axum::body::Body::from_stream(stream)).into_response()
        }
        Method::PUT => {
            let body = match axum::body::to_bytes(request.into_body(), 1024 * 1024 * 1024).await {
                Ok(body) => body,
                Err(error) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response();
                }
            };
            match state.storage.replace_payload(&collection, &id, &body).await {
                Ok(Some((bytes_written, path))) => (
                    StatusCode::OK,
                    Json(json!({
                        "id": id,
                        "bytes_written": bytes_written,
                        "payload_path": path.to_string_lossy().to_string(),
                    })),
                )
                    .into_response(),
                Ok(None) => (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "record not found"})),
                )
                    .into_response(),
                Err(error) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            }
        }
        Method::DELETE => match state.storage.delete_payload(&collection, &id).await {
            Ok(true) => StatusCode::NO_CONTENT.into_response(),
            Ok(false) => (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "record not found"})),
            )
                .into_response(),
            Err(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": error.to_string()})),
            )
                .into_response(),
        },
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

async fn tracks_alias_handler(State(state): State<ServerState>) -> impl IntoResponse {
    compatibility_list_handler(state, "tracks").await
}

async fn tracks_alias_create_handler(
    State(state): State<ServerState>,
    request: Request,
) -> impl IntoResponse {
    compatibility_create_handler(state, "tracks", request).await
}

async fn playlists_alias_handler(State(state): State<ServerState>) -> impl IntoResponse {
    compatibility_list_handler(state, "playlists").await
}

async fn playlists_alias_create_handler(
    State(state): State<ServerState>,
    request: Request,
) -> impl IntoResponse {
    compatibility_create_handler(state, "playlists", request).await
}

async fn media_alias_handler(State(state): State<ServerState>) -> impl IntoResponse {
    compatibility_list_handler(state, "media").await
}

async fn media_alias_create_handler(
    State(state): State<ServerState>,
    request: Request,
) -> impl IntoResponse {
    compatibility_create_handler(state, "media", request).await
}

async fn tracks_alias_item_handler(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
    request: Request,
) -> impl IntoResponse {
    collection_item_handler(State(state), AxumPath(("tracks".to_string(), id)), request).await
}

async fn playlists_alias_item_handler(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
    request: Request,
) -> impl IntoResponse {
    collection_item_handler(
        State(state),
        AxumPath(("playlists".to_string(), id)),
        request,
    )
    .await
}

async fn media_alias_item_handler(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
    request: Request,
) -> impl IntoResponse {
    collection_item_handler(State(state), AxumPath(("media".to_string(), id)), request).await
}

async fn tracks_alias_file_handler(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
    request: Request,
) -> impl IntoResponse {
    collection_file_handler(State(state), AxumPath(("tracks".to_string(), id)), request).await
}

async fn media_alias_file_handler(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
    request: Request,
) -> impl IntoResponse {
    collection_file_handler(State(state), AxumPath(("media".to_string(), id)), request).await
}

async fn compatibility_list_handler(
    state: ServerState,
    collection: &str,
) -> axum::response::Response {
    match state.storage.list_records(collection).await {
        Ok(records) => (StatusCode::OK, Json(records)).into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": error.to_string()})),
        )
            .into_response(),
    }
}

async fn compatibility_create_handler(
    state: ServerState,
    collection: &str,
    request: Request,
) -> axum::response::Response {
    let body = match axum::body::to_bytes(request.into_body(), 64 * 1024 * 1024).await {
        Ok(body) => body,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": error.to_string()})),
            )
                .into_response();
        }
    };
    let metadata = match serde_json::from_slice::<Value>(&body) {
        Ok(value) => value,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("invalid JSON body: {error}")})),
            )
                .into_response();
        }
    };

    match state.storage.create_json_record(collection, metadata).await {
        Ok(record) => (StatusCode::CREATED, Json(record)).into_response(),
        Err(error) => (
            match_storage_error(&error),
            Json(json!({"error": error.to_string()})),
        )
            .into_response(),
    }
}

fn match_storage_error(error: &StorageError) -> StatusCode {
    match error {
        StorageError::MissingSchema { .. } | StorageError::MetadataValidation { .. } => {
            StatusCode::BAD_REQUEST
        }
        StorageError::SchemaCompile { .. }
        | StorageError::Sqlx { .. }
        | StorageError::Io { .. } => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn parse_range(
    range: Option<&str>,
    length: u64,
) -> Result<(u64, u64), Option<axum::response::Response>> {
    let Some(range) = range else {
        if length == 0 {
            return Ok((0, 0));
        }
        return Err(None);
    };

    if length == 0 {
        return Err(Some(
            (
                StatusCode::RANGE_NOT_SATISFIABLE,
                HeaderMap::new(),
                Json(json!({"error": "range not satisfiable"})),
            )
                .into_response(),
        ));
    }

    let bytes = range.trim().strip_prefix("bytes=");
    let Some(bytes) = bytes else {
        return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response()));
    };
    let (start_text, end_text) = match bytes.split_once('-') {
        Some(parts) => parts,
        None => return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response())),
    };

    if start_text.is_empty() {
        let suffix: u64 = end_text.parse().unwrap_or(0);
        if suffix == 0 {
            return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response()));
        }
        let start = length.saturating_sub(suffix);
        return Ok((start, length - 1));
    }

    let start: u64 = match start_text.parse() {
        Ok(start) => start,
        Err(_) => return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response())),
    };
    if start >= length {
        return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response()));
    }
    let end = if end_text.is_empty() {
        length - 1
    } else {
        match end_text.parse::<u64>() {
            Ok(end) => end.min(length - 1),
            Err(_) => return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response())),
        }
    };
    if end < start {
        return Err(Some(StatusCode::RANGE_NOT_SATISFIABLE.into_response()));
    }
    Ok((start, end))
}

fn method_router_for(endpoint: &CustomEndpoint) -> Result<MethodRouter<ServerState>, ServerError> {
    let method = endpoint.method.to_ascii_uppercase();
    let endpoint_path = endpoint.path.clone();
    let sql_query = endpoint.sql_query.clone();

    let handler = move |State(state): State<ServerState>| {
        let sql_query = sql_query.clone();
        async move {
            match sqlx::query(&sql_query)
                .fetch_all(state.storage.pool())
                .await
            {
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
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )
            "#
        ))
        .execute(pool)
        .await
        .map_err(|source| ServerError::SqlitePool { source })?;

        let existing_count: (i64,) =
            sqlx::query_as(&format!("SELECT COUNT(*) FROM {table_name_sql}"))
                .fetch_one(pool)
                .await
                .map_err(|source| ServerError::SqlitePool { source })?;

        if existing_count.0 == 0 {
            sqlx::query(&format!(
                "INSERT INTO {table_name_sql} (id, name) VALUES (?1, ?2)"
            ))
            .bind("001")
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
        let contents =
            fs::read_to_string(&resolved_path).map_err(|source| ServerError::ReadSchema {
                path: resolved_path.clone(),
                source,
            })?;

        let mut schema_json: Value =
            serde_json::from_str(&contents).map_err(|source| ServerError::ParseSchema {
                path: resolved_path.clone(),
                source,
            })?;

        if let Value::Object(map) = &mut schema_json {
            map.entry("x-file-upload".to_string())
                .or_insert(Value::Bool(true));
        }

        let collection_name = collection_name_from_schema_path(schema_path).ok_or_else(|| {
            ServerError::ReadSchema {
                path: resolved_path.clone(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "schema file name must have a stem",
                ),
            }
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
    use std::path::Path;
    use tempfile::tempdir;
    use tower::ServiceExt;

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
    async fn json_crud_and_file_range_work() {
        let config = AppConfig {
            branding: crate::config::Branding {
                name: "api_basement".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec!["schemas/objects.schema.json".into()],
            custom_endpoints: vec![],
            cors_origins: vec!["http://localhost:5173".to_string()],
            tunnel: Default::default(),
        };

        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "name": {"type": "string"}
                },
                "required": ["name"],
                "additionalProperties": true,
                "x-file-upload": true
            }))
            .expect("schema should compile"),
        );
        let tempdir = tempfile::tempdir().expect("tempdir");
        let storage = StorageEngine::in_memory(schemas, tempdir.path())
            .await
            .expect("storage should initialize");
        let file_storage = storage.clone();

        let auth = test_auth_manager();
        let setup_token = auth.sign_setup_token(&config);
        let bearer = setup_token
            .split_once("token=")
            .map(|(_, value)| value.to_string())
            .expect("setup token should contain bearer jwt");

        let router = build_router(&config, storage, auth).expect("router should build");

        let create_response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/objects")
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"Test"}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(create_response.status(), StatusCode::CREATED);
        let create_body = axum::body::to_bytes(create_response.into_body(), usize::MAX)
            .await
            .expect("body should be readable");
        let created: Value = serde_json::from_slice(&create_body).expect("JSON should parse");
        let id = created["id"]
            .as_str()
            .or_else(|| created["id"].as_i64().map(|_| ""))
            .unwrap_or_default();
        let id = if id.is_empty() {
            created["id"].to_string().trim_matches('"').to_string()
        } else {
            id.to_string()
        };

        file_storage
            .replace_payload("objects", &id, b"0123456789")
            .await
            .expect("payload should be replaced")
            .expect("record should exist");

        let range_response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/api/v1/objects/{id}/file"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .header(axum::http::header::RANGE, "bytes=2-5")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(range_response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            range_response.headers()[header::CONTENT_RANGE],
            "bytes 2-5/10"
        );

        let preflight = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/api/v1/objects")
                    .header(header::ORIGIN, "http://localhost:5173")
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(
            preflight.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            "http://localhost:5173"
        );

        let put_response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri(format!("/api/v1/objects/{id}"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"Updated"}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(put_response.status(), StatusCode::OK);

        let delete_response = router
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri(format!("/api/v1/objects/{id}"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(delete_response.status(), StatusCode::NO_CONTENT);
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
                sql_query:
                    "SELECT id, name, created_at FROM tracks ORDER BY created_at DESC LIMIT 10;"
                        .to_string(),
            }],
            cors_origins: vec![],
            tunnel: Default::default(),
        };

        let storage = test_storage_engine().await;

        seed_demo_data(storage.pool(), &config)
            .await
            .expect("demo db should seed");

        let router =
            build_router(&config, storage, test_auth_manager()).expect("router should build");
        let unauthenticated_router = router.clone();
        let response = unauthenticated_router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/tracks/recent")
                    .header(
                        axum::http::header::AUTHORIZATION,
                        "Bearer invalid.token.value",
                    )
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
            .header(
                axum::http::header::AUTHORIZATION,
                format!("Bearer {bearer_token}"),
            )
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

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
    compatibility_routes: Arc<HashMap<String, String>>,
    ai_config_path: Option<PathBuf>,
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

    let storage = StorageEngine::new(pool, schemas, storage_directory(&config, config_dir)).await?;

    run_with_storage_engine(config, config_dir, bind, storage).await
}

pub async fn run_with_storage_engine(
    config: AppConfig,
    config_dir: Option<&std::path::Path>,
    bind: SocketAddr,
    storage: StorageEngine,
) -> Result<(), ServerError> {
    let auth =
        AuthManager::load_or_create(config_dir).map_err(|source| ServerError::Auth { source })?;

    seed_demo_data(storage.pool(), &config).await?;

    let tunnel = crate::tunnel::spawn(
        TunnelBackendSelection::from_config(&config),
        TunnelConfig::from_bind(bind, config.tunnel_domain(), config.tunnel_subdomain()),
    );
    let _tunnel_guard = tunnel;

    let router = build_router_with_ai_config(
        &config,
        storage,
        auth,
        config_dir.map(|path| path.join(".cloud-shell/ai.json")),
    )?;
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
    build_router_with_ai_config(config, storage, auth, None)
}

pub fn build_router_with_ai_config(
    config: &AppConfig,
    storage: StorageEngine,
    auth: AuthManager,
    ai_config_path: Option<PathBuf>,
) -> Result<Router, ServerError> {
    let allowed_collections = config
        .schema_paths
        .iter()
        .filter_map(|path| collection_name_from_schema_path(path))
        .collect::<BTreeSet<_>>();
    let compatibility_routes = config
        .compatibility_routes
        .iter()
        .map(|route| (route.alias.clone(), route.collection.clone()))
        .collect::<HashMap<_, _>>();

    let state = ServerState {
        storage,
        allowed_collections: Arc::new(allowed_collections),
        compatibility_routes: Arc::new(compatibility_routes),
        ai_config_path,
        auth,
    };

    let mut router = Router::new()
        .route("/", get(root_handler))
        .route("/api/health", get(health_handler))
        .route("/api/ai/status", get(ai_status_handler))
        .route("/api/ai/complete", post(ai_complete_handler))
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
            "/api/{alias}",
            get(generic_alias_list_handler).post(generic_alias_create_handler),
        )
        .route(
            "/api/{alias}/{id}",
            get(generic_alias_item_handler)
                .put(generic_alias_item_handler)
                .delete(generic_alias_item_handler),
        )
        .route(
            "/api/{alias}/{id}/{blob}",
            get(generic_alias_blob_handler)
                .put(generic_alias_blob_handler)
                .delete(generic_alias_blob_handler),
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

#[derive(Clone, Default, serde::Deserialize)]
struct AiProxyConfig {
    provider: String,
    api_key: String,
    base_url: String,
    model: String,
}

#[derive(serde::Deserialize)]
struct AiCompleteRequest {
    prompt: Option<String>,
    messages: Option<Vec<AiCompleteMessage>>,
    model: Option<String>,
}

#[derive(serde::Deserialize)]
struct AiCompleteMessage {
    role: String,
    content: String,
}

fn read_ai_proxy_config(state: &ServerState) -> Option<AiProxyConfig> {
    let path = state.ai_config_path.as_ref()?;
    let contents = fs::read_to_string(path).ok()?;
    serde_json::from_str(&contents).ok()
}

async fn ai_status_handler(State(state): State<ServerState>) -> impl IntoResponse {
    let Some(config) = read_ai_proxy_config(&state) else {
        return (
            StatusCode::OK,
            Json(json!({
                "configured": false,
                "provider": null,
                "model": null,
            })),
        )
            .into_response();
    };
    let configured = !config.model.trim().is_empty()
        && (config.provider == "ollama" || !config.api_key.trim().is_empty());
    (
        StatusCode::OK,
        Json(json!({
            "configured": configured,
            "provider": config.provider,
            "model": config.model,
        })),
    )
        .into_response()
}

async fn ai_complete_handler(
    State(state): State<ServerState>,
    Json(request): Json<AiCompleteRequest>,
) -> impl IntoResponse {
    let Some(config) = read_ai_proxy_config(&state) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"AI provider is not configured"})),
        )
            .into_response();
    };
    let model = request
        .model
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| config.model.clone());
    if model.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"AI model is not configured"})),
        )
            .into_response();
    }

    let messages = request.messages.unwrap_or_else(|| {
        vec![AiCompleteMessage {
            role: "user".to_string(),
            content: request.prompt.unwrap_or_default(),
        }]
    });
    let client = reqwest::Client::new();
    let result = match config.provider.as_str() {
        "anthropic" => ai_proxy_anthropic(&client, &config, &model, &messages).await,
        "ollama" => ai_proxy_ollama(&client, &config, &model, &messages).await,
        "openai" | "openai-compatible" => {
            ai_proxy_openai(&client, &config, &model, &messages).await
        }
        _ => Err("Unsupported AI provider".to_string()),
    };
    match result {
        Ok(reply) => (StatusCode::OK, Json(json!({"reply": reply}))).into_response(),
        Err(error) => (StatusCode::BAD_GATEWAY, Json(json!({"error": error}))).into_response(),
    }
}

async fn ai_proxy_openai(
    client: &reqwest::Client,
    config: &AiProxyConfig,
    model: &str,
    messages: &[AiCompleteMessage],
) -> Result<String, String> {
    let base_url = if config.base_url.trim().is_empty() {
        "https://api.openai.com/v1"
    } else {
        config.base_url.trim_end_matches('/')
    };
    let request_messages = messages
        .iter()
        .filter(|message| message.role == "user" || message.role == "assistant")
        .map(|message| json!({"role": message.role, "content": message.content}))
        .collect::<Vec<_>>();
    let response = client
        .post(format!("{base_url}/chat/completions"))
        .bearer_auth(&config.api_key)
        .json(&json!({"model": model, "messages": request_messages, "temperature": 0.2}))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("AI provider returned {}.", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    Ok(value
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or("No response was returned.")
        .to_string())
}

async fn ai_proxy_anthropic(
    client: &reqwest::Client,
    config: &AiProxyConfig,
    model: &str,
    messages: &[AiCompleteMessage],
) -> Result<String, String> {
    let request_messages = messages
        .iter()
        .filter(|message| message.role == "user" || message.role == "assistant")
        .map(|message| json!({"role": message.role, "content": message.content}))
        .collect::<Vec<_>>();
    let response = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", &config.api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({"model": model, "max_tokens": 4096, "messages": request_messages}))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("AI provider returned {}.", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    Ok(value
        .get("content")
        .and_then(Value::as_array)
        .and_then(|parts| {
            parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .next()
        })
        .unwrap_or("No response was returned.")
        .to_string())
}

async fn ai_proxy_ollama(
    client: &reqwest::Client,
    config: &AiProxyConfig,
    model: &str,
    messages: &[AiCompleteMessage],
) -> Result<String, String> {
    let base_url = if config.base_url.trim().is_empty() {
        "http://127.0.0.1:11434"
    } else {
        config.base_url.trim_end_matches('/')
    };
    let request_messages = messages
        .iter()
        .filter(|message| message.role == "user" || message.role == "assistant")
        .map(|message| json!({"role": message.role, "content": message.content}))
        .collect::<Vec<_>>();
    let response = client
        .post(format!("{base_url}/api/chat"))
        .json(&json!({"model": model, "messages": request_messages, "stream": false}))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("AI provider returned {}.", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| error.to_string())?;
    Ok(value
        .pointer("/message/content")
        .and_then(Value::as_str)
        .unwrap_or("No response was returned.")
        .to_string())
}

async fn client_sdk_handler() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        r#"const createBasementClient = ({url, token}) => {
  const base = String(url || "").replace(/\/$/, "");
  const authHeaders = token ? {Authorization:`Bearer ${token}`} : {};
  const jsonHeaders = {"Content-Type":"application/json", ...authHeaders};
  const request = async (path, options = {}) => {
    const response = await fetch(`${base}${path}`, options);
    if (!response.ok) {
      let detail = "";
      try { detail = await response.text(); } catch (_error) {}
      throw new Error(`api_basement ${response.status}: ${detail || response.statusText}`);
    }
    return response;
  };
  const collection = (name) => ({
    list: async () => (await request(`/api/v1/${encodeURIComponent(name)}`, {headers:authHeaders})).json(),
    get: async (id) => (await request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}`, {headers:authHeaders})).json(),
    create: async (data) => (await request(`/api/v1/${encodeURIComponent(name)}`, {method:"POST", headers:jsonHeaders, body:JSON.stringify(data)})).json(),
    update: async (id, data) => (await request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}`, {method:"PUT", headers:jsonHeaders, body:JSON.stringify(data)})).json(),
    remove: (id) => request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}`, {method:"DELETE", headers:authHeaders}).then(r => r.status === 204 ? null : r.json()),
    file: (id) => request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}/file`, {headers:authHeaders}).then(r => r.blob()),
    artwork: (id) => request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}/artwork`, {headers:authHeaders}).then(r => r.blob()),
    uploadFile: (id, blob, contentType) => request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}/file`, {method:"PUT", headers:{...authHeaders, "Content-Type":contentType || "application/octet-stream"}, body:blob}).then(r => r.json()),
    uploadArtwork: (id, blob, contentType) => request(`/api/v1/${encodeURIComponent(name)}/${encodeURIComponent(id)}/artwork`, {method:"PUT", headers:{...authHeaders, "Content-Type":contentType || "application/octet-stream"}, body:blob}).then(r => r.json())
  });
  return {
    collection,
    health: () => request("/api/health").then(r => r.json()),
    aiStatus: () => request("/api/ai/status", {headers:authHeaders}).then(r => r.json()),
    aiComplete: (prompt, options = {}) => request("/api/ai/complete", {method:"POST", headers:jsonHeaders, body:JSON.stringify({prompt, ...options})}).then(r => r.json())
  };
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
        ])
        .expose_headers([
            header::ACCEPT_RANGES,
            header::CONTENT_RANGE,
            header::CONTENT_LENGTH,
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
            AuthError::InvalidBearer | AuthError::InvalidToken | AuthError::ExpiredToken => {
                StatusCode::UNAUTHORIZED
            }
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
        let mut payload_content_type = "application/octet-stream".to_string();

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
                Some("file") | Some("payload") | Some("image") => {
                    if let Some(content_type) = field.headers().get(header::CONTENT_TYPE) {
                        if let Ok(content_type) = content_type.to_str() {
                            payload_content_type = content_type.to_string();
                        }
                    }
                    match field.bytes().await {
                        Ok(bytes) => payload_bytes = Some(bytes.to_vec()),
                        Err(error) => {
                            return (
                                StatusCode::BAD_REQUEST,
                                Json(json!({"error": format!("invalid file field: {error}")})),
                            )
                                .into_response();
                        }
                    }
                }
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
            .store_record_with_content_type(
                &collection,
                metadata,
                VecAsyncReader::new(payload_bytes),
                &payload_content_type,
            )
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
            let found = match state.storage.get_record_file(&collection, &id).await {
                Ok(found) => found,
                Err(error) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response();
                }
            };
            let Some((_, _, Some(path), bytes_written, content_type)) = found else {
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
                    content_type.parse().expect("static content type"),
                );
                headers.insert(header::CONTENT_LENGTH, "0".parse().expect("length header"));
                if range.is_some() {
                    headers.insert(
                        header::CONTENT_RANGE,
                        "bytes */0".parse().expect("range header"),
                    );
                    return (
                        StatusCode::RANGE_NOT_SATISFIABLE,
                        headers,
                        axum::body::Body::empty(),
                    )
                        .into_response();
                }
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
                content_type.parse().expect("static content type"),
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
            let content_type = request
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("application/octet-stream")
                .to_string();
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
            match state
                .storage
                .replace_payload_with_content_type(&collection, &id, &body, &content_type)
                .await
            {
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

fn resolve_compatibility_collection(state: &ServerState, alias: &str) -> Option<String> {
    let collection = state.compatibility_routes.get(alias)?.clone();
    state
        .allowed_collections
        .contains(&collection)
        .then_some(collection)
}

async fn generic_alias_list_handler(
    State(state): State<ServerState>,
    AxumPath(alias): AxumPath<String>,
) -> axum::response::Response {
    let Some(collection) = resolve_compatibility_collection(&state, &alias) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown compatibility route"})),
        )
            .into_response();
    };
    collection_list_handler(State(state), AxumPath(collection))
        .await
        .into_response()
}

async fn generic_alias_create_handler(
    State(state): State<ServerState>,
    AxumPath(alias): AxumPath<String>,
    request: Request,
) -> axum::response::Response {
    let Some(collection) = resolve_compatibility_collection(&state, &alias) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown compatibility route"})),
        )
            .into_response();
    };
    collection_create_handler(State(state), AxumPath(collection), request)
        .await
        .into_response()
}

async fn generic_alias_item_handler(
    State(state): State<ServerState>,
    AxumPath((alias, id)): AxumPath<(String, String)>,
    request: Request,
) -> axum::response::Response {
    let Some(collection) = resolve_compatibility_collection(&state, &alias) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown compatibility route"})),
        )
            .into_response();
    };
    collection_item_handler(State(state), AxumPath((collection, id)), request)
        .await
        .into_response()
}

async fn generic_alias_blob_handler(
    State(state): State<ServerState>,
    AxumPath((alias, id, blob)): AxumPath<(String, String, String)>,
    request: Request,
) -> axum::response::Response {
    let Some(collection) = resolve_compatibility_collection(&state, &alias) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown compatibility route"})),
        )
            .into_response();
    };
    if blob != "file" && blob != "artwork" {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "unknown blob route"})),
        )
            .into_response();
    }
    collection_file_handler(State(state), AxumPath((collection, id)), request)
        .await
        .into_response()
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
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_RANGE,
            "bytes */0".parse().expect("range header"),
        );
        return Err(Some(
            (
                StatusCode::RANGE_NOT_SATISFIABLE,
                headers,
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
        let table_exists: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1")
                .bind(&table_name)
                .fetch_one(pool)
                .await
                .map_err(|source| ServerError::SqlitePool { source })?;
        if table_exists.0 == 0 {
            continue;
        }

        let existing_count: (i64,) =
            sqlx::query_as(&format!("SELECT COUNT(*) FROM {table_name_sql}"))
                .fetch_one(pool)
                .await
                .map_err(|source| ServerError::SqlitePool { source })?;

        if existing_count.0 == 0 {
            let table_columns = sqlx::query(&format!("PRAGMA table_info({table_name_sql})"))
                .fetch_all(pool)
                .await
                .map_err(|source| ServerError::SqlitePool { source })?;
            let column_names = table_columns
                .iter()
                .filter_map(|row| row.try_get::<String, _>("name").ok())
                .collect::<std::collections::BTreeSet<_>>();
            let has_name = column_names.contains("name");
            if has_name {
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

fn storage_directory(config: &AppConfig, config_dir: Option<&Path>) -> PathBuf {
    if let Some(storage_dir) = &config.storage_dir {
        if storage_dir.is_absolute() {
            return storage_dir.clone();
        }
        return resolve_config_path(config_dir, storage_dir);
    }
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
            storage_dir: None,
            custom_endpoints: vec![],
            cors_origins: vec!["http://localhost:5173".to_string()],
            tunnel: Default::default(),
            app_packs: vec![],
            compatibility_routes: vec![],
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
            .replace_payload_with_content_type("objects", &id, b"0123456789", "audio/mpeg")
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
        assert_eq!(range_response.headers()[header::CONTENT_TYPE], "audio/mpeg");
        assert_eq!(range_response.headers()[header::ACCEPT_RANGES], "bytes");

        for (range, expected_status, expected_content_range) in [
            (
                "bytes=0-0",
                StatusCode::PARTIAL_CONTENT,
                Some("bytes 0-0/10"),
            ),
            (
                "bytes=2-",
                StatusCode::PARTIAL_CONTENT,
                Some("bytes 2-9/10"),
            ),
            (
                "bytes=-3",
                StatusCode::PARTIAL_CONTENT,
                Some("bytes 7-9/10"),
            ),
            ("bytes=20-", StatusCode::RANGE_NOT_SATISFIABLE, None),
            ("bytes=bad", StatusCode::RANGE_NOT_SATISFIABLE, None),
            ("bytes=7-2", StatusCode::RANGE_NOT_SATISFIABLE, None),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(Method::GET)
                        .uri(format!("/api/v1/objects/{id}/file"))
                        .header(
                            axum::http::header::AUTHORIZATION,
                            format!("Bearer {bearer}"),
                        )
                        .header(header::RANGE, range)
                        .body(Body::empty())
                        .expect("request should build"),
                )
                .await
                .expect("request should succeed");
            assert_eq!(response.status(), expected_status);
            if let Some(content_range) = expected_content_range {
                assert_eq!(response.headers()[header::CONTENT_RANGE], content_range);
            }
        }

        file_storage
            .replace_payload("objects", &id, b"")
            .await
            .expect("empty payload should be replaced")
            .expect("record should exist");
        let empty_response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/api/v1/objects/{id}/file"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .header(header::RANGE, "bytes=0-0")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(empty_response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(empty_response.headers()[header::CONTENT_RANGE], "bytes */0");

        file_storage
            .replace_payload("objects", &id, b"0123456789")
            .await
            .expect("payload should be restored")
            .expect("record should exist");

        let replace_payload = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri(format!("/api/v1/objects/{id}/file"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .header(header::CONTENT_TYPE, "video/mp4")
                    .body(Body::from("abcdefghij"))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(replace_payload.status(), StatusCode::OK);

        let replaced_file = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/api/v1/objects/{id}/file"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .header(header::RANGE, "bytes=1-3")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(replaced_file.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(replaced_file.headers()[header::CONTENT_TYPE], "video/mp4");
        assert_eq!(
            replaced_file.headers()[header::CONTENT_RANGE],
            "bytes 1-3/10"
        );

        let unknown_payload_put = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri("/api/v1/objects/999999/file")
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .body(Body::from("missing"))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(unknown_payload_put.status(), StatusCode::NOT_FOUND);

        let delete_payload = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri(format!("/api/v1/objects/{id}/file"))
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {bearer}"),
                    )
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(delete_payload.status(), StatusCode::NO_CONTENT);

        let metadata_after_payload_delete = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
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
        assert_eq!(metadata_after_payload_delete.status(), StatusCode::OK);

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
    async fn seed_demo_data_skips_tables_without_name() {
        let tempdir = tempdir().expect("tempdir should create");
        let storage = StorageEngine::in_memory(HashMap::new(), tempdir.path())
            .await
            .expect("storage should initialize");
        sqlx::query(
            r#"
            CREATE TABLE generated (
                id TEXT PRIMARY KEY,
                bio TEXT,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )
            "#,
        )
        .execute(storage.pool())
        .await
        .expect("generated table should create");
        let mut config = test_config(vec![], vec![]);
        config.schema_paths = vec!["schemas/generated.schema.json".into()];

        seed_demo_data(storage.pool(), &config)
            .await
            .expect("seed demo data should tolerate no name column");
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM generated")
            .fetch_one(storage.pool())
            .await
            .expect("generated table should remain queryable");
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn ai_complete_routes_ollama_messages() {
        let mock_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("mock ollama listener should bind");
        let mock_address = mock_listener.local_addr().unwrap();
        let mock_server = tokio::spawn(async move {
            let (mut stream, _) = mock_listener.accept().await.unwrap();
            let mut request = vec![0_u8; 16 * 1024];
            let bytes = tokio::io::AsyncReadExt::read(&mut stream, &mut request)
                .await
                .unwrap();
            assert!(String::from_utf8_lossy(&request[..bytes]).contains("/api/chat"));
            let response = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"message\":{\"role\":\"assistant\",\"content\":\"Mock AI reply\"}}";
            tokio::io::AsyncWriteExt::write_all(&mut stream, response.as_bytes())
                .await
                .unwrap();
        });

        let ai_tempdir = tempdir().unwrap();
        let ai_dir = ai_tempdir.path().join(".cloud-shell");
        std::fs::create_dir_all(&ai_dir).unwrap();
        std::fs::write(
            ai_dir.join("ai.json"),
            serde_json::to_string_pretty(&json!({
                "provider":"ollama",
                "api_key":"",
                "base_url":format!("http://{}", mock_address),
                "model":"llama3.2"
            }))
            .unwrap(),
        )
        .unwrap();

        let mut config = test_config(vec!["*".to_string()], vec![]);
        config.schema_paths = vec!["schemas/objects.schema.json".into()];
        let storage_tempdir = tempdir().unwrap();
        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "$schema":"https://json-schema.org/draft/2020-12/schema",
                "type":"object",
                "properties":{"name":{"type":"string"}},
                "required":["name"],
                "additionalProperties":true
            }))
            .unwrap(),
        );
        let storage = StorageEngine::in_memory(schemas, storage_tempdir.path())
            .await
            .unwrap();
        let auth = test_auth_manager();
        let bearer = bearer_for(&auth, &config);
        let router =
            build_router_with_ai_config(&config, storage, auth, Some(ai_dir.join("ai.json")))
                .unwrap();

        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/ai/complete")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"prompt":"Hello"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["reply"], "Mock AI reply");
        mock_server.await.unwrap();
    }

    #[tokio::test]
    async fn ai_status_and_sdk_routes_work() {
        let config = test_config(vec!["*".to_string()], vec![]);
        let ai_tempdir = tempdir().expect("tempdir should create");
        let ai_dir = ai_tempdir.path().join(".cloud-shell");
        std::fs::create_dir_all(&ai_dir).unwrap();
        std::fs::write(
            ai_dir.join("ai.json"),
            r#"{"provider":"ollama","api_key":"","base_url":"http://127.0.0.1:11434","model":"llama3.2"}"#,
        )
        .unwrap();
        let storage_tempdir = tempdir().expect("storage tempdir should create");
        let mut schemas = HashMap::new();
        schemas.insert(
            "objects".to_string(),
            StorageEngine::collection_schema_from_value(json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {"name":{"type":"string"}},
                "required":["name"],
                "additionalProperties":true
            }))
            .expect("schema should compile"),
        );
        let storage = StorageEngine::in_memory(schemas, storage_tempdir.path())
            .await
            .expect("storage should initialize");
        let auth = test_auth_manager();
        let router = build_router_with_ai_config(
            &config,
            storage,
            auth.clone(),
            Some(ai_dir.join("ai.json")),
        )
        .expect("router should build");
        let bearer = bearer_for(&auth, &config);

        let missing_auth = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/ai/status")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(missing_auth.status(), StatusCode::UNAUTHORIZED);

        let ai_status = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/ai/status")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(ai_status.status(), StatusCode::OK);
        let body = axum::body::to_bytes(ai_status.into_body(), usize::MAX)
            .await
            .unwrap();
        let status: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(status["configured"], true);
        assert_eq!(status["provider"], "ollama");
        assert_eq!(status["model"], "llama3.2");

        let sdk = router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/sdk/client.js")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(sdk.status(), StatusCode::OK);
        let sdk_body = axum::body::to_bytes(sdk.into_body(), usize::MAX)
            .await
            .unwrap();
        let sdk_text = String::from_utf8(sdk_body.to_vec()).unwrap();
        assert!(sdk_text.contains("uploadFile"));
        assert!(sdk_text.contains("aiComplete"));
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
            storage_dir: None,
            custom_endpoints: vec![CustomEndpoint {
                method: "GET".to_string(),
                path: "/api/v1/tracks/recent".to_string(),
                sql_query:
                    "SELECT id, name, created_at FROM tracks ORDER BY created_at DESC LIMIT 10;"
                        .to_string(),
            }],
            cors_origins: vec![],
            tunnel: Default::default(),
            app_packs: vec![],
            compatibility_routes: vec![],
        };

        let storage = test_storage_engine().await;
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )
            "#,
        )
        .execute(storage.pool())
        .await
        .expect("tracks table should create");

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

    fn test_config(cors_origins: Vec<String>, custom_endpoints: Vec<CustomEndpoint>) -> AppConfig {
        AppConfig {
            branding: crate::config::Branding {
                name: "api_basement".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec!["schemas/objects.schema.json".into()],
            storage_dir: None,
            custom_endpoints,
            cors_origins,
            tunnel: Default::default(),
            app_packs: vec![],
            compatibility_routes: vec![],
        }
    }

    fn bearer_for(auth: &AuthManager, config: &AppConfig) -> String {
        auth.sign_setup_token(config)
            .split_once("token=")
            .map(|(_, token)| token.to_string())
            .expect("setup token should contain bearer jwt")
    }

    #[test]
    fn parse_range_covers_closed_open_suffix_empty_and_invalid_ranges() {
        assert!(matches!(parse_range(None, 10), Err(None)));
        assert!(matches!(parse_range(None, 0), Ok((0, 0))));
        assert!(matches!(parse_range(Some("bytes=0-0"), 10), Ok((0, 0))));
        assert!(matches!(parse_range(Some("bytes=-1"), 10), Ok((9, 9))));
        assert!(matches!(parse_range(Some("bytes=2-5"), 10), Ok((2, 5))));
        assert!(matches!(parse_range(Some("bytes=5-"), 10), Ok((5, 9))));
        assert!(matches!(parse_range(Some("bytes=-3"), 10), Ok((7, 9))));
        assert!(matches!(parse_range(Some("bytes=2-100"), 10), Ok((2, 9))));
        assert!(matches!(parse_range(Some("bytes=20-30"), 10), Err(Some(_))));
        assert!(matches!(parse_range(Some("bytes=7-2"), 10), Err(Some(_))));
        assert!(matches!(parse_range(Some("items=2-5"), 10), Err(Some(_))));
        assert!(matches!(parse_range(Some("bytes=-0"), 10), Err(Some(_))));
        assert!(matches!(
            parse_range(Some("bytes=abc-def"), 10),
            Err(Some(_))
        ));
    }

    #[test]
    fn invalid_custom_method_and_route_helpers_are_testable() {
        let invalid = CustomEndpoint {
            method: "PATCH".to_string(),
            path: "/api/v1/invalid".to_string(),
            sql_query: "SELECT 1".to_string(),
        };
        assert!(matches!(
            method_router_for(&invalid),
            Err(ServerError::InvalidMethod { .. })
        ));

        assert_eq!(
            collection_name_from_schema_path(Path::new("schemas/objects.schema.json")),
            Some("objects".to_string())
        );
        assert_eq!(
            collection_name_from_schema_path(Path::new("objects.json")),
            Some("objects".to_string())
        );
        assert_eq!(collection_name_from_schema_path(Path::new("")), None);
        assert_eq!(
            resolve_config_path(Some(Path::new("/project")), Path::new("schemas/a.json")),
            PathBuf::from("/project/schemas/a.json")
        );
        assert_eq!(
            resolve_config_path(None, Path::new("schemas/a.json")),
            PathBuf::from("schemas/a.json")
        );
    }

    #[tokio::test]
    async fn public_routes_auth_and_json_crud_validation_work() {
        let auth_tempdir = tempdir().expect("tempdir should create");
        let auth = AuthManager::load_or_create(Some(auth_tempdir.path()))
            .expect("auth manager should initialize");
        let config = test_config(vec!["http://allowed.example".to_string()], vec![]);

        let storage_tempdir = tempdir().expect("storage tempdir should create");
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
                "additionalProperties": false,
                "x-file-upload": true
            }))
            .expect("schema should compile"),
        );
        let storage = StorageEngine::in_memory(schemas, storage_tempdir.path())
            .await
            .expect("storage should initialize");
        let router = build_router(&config, storage, auth.clone()).expect("router should build");
        let bearer = bearer_for(&auth, &config);

        for uri in ["/", "/api/health", "/sdk/client.js"] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(Method::GET)
                        .uri(uri)
                        .body(Body::empty())
                        .expect("request should build"),
                )
                .await
                .expect("request should succeed");
            assert!(response.status().is_success(), "{uri} should be public");
        }

        let missing_auth = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/objects")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(missing_auth.status(), StatusCode::UNAUTHORIZED);

        let unknown_collection = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/missing")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(unknown_collection.status(), StatusCode::NOT_FOUND);

        let uninstalled_pack_alias = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/tasks")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(uninstalled_pack_alias.status(), StatusCode::NOT_FOUND);

        let invalid_json = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/objects")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{bad"))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(invalid_json.status(), StatusCode::BAD_REQUEST);

        let missing_name = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/objects")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"unexpected":true}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(missing_name.status(), StatusCode::BAD_REQUEST);

        let extra_field = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/objects")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"Alpha","extra":true}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(extra_field.status(), StatusCode::CREATED);

        let create = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/objects")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"Alpha"}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(create.status(), StatusCode::CREATED);
        let body = axum::body::to_bytes(create.into_body(), usize::MAX)
            .await
            .unwrap();
        let created: Value = serde_json::from_slice(&body).unwrap();
        let id = created["id"].as_str().unwrap_or("").to_string();
        assert!(!id.is_empty());

        let get_by_number = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!("/api/v1/objects/{id}"))
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(get_by_number.status(), StatusCode::OK);

        let put = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri(format!("/api/v1/objects/{id}"))
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"Beta"}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(put.status(), StatusCode::OK);

        let unknown_put = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri("/api/v1/objects/999999")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"name":"Missing"}"#))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(unknown_put.status(), StatusCode::NOT_FOUND);

        let unknown_delete = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::DELETE)
                    .uri("/api/v1/objects/999999")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(unknown_delete.status(), StatusCode::NOT_FOUND);

        let allowed_preflight = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/api/v1/objects")
                    .header(header::ORIGIN, "http://allowed.example")
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(
            allowed_preflight.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            "http://allowed.example"
        );

        let denied_preflight = router
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/api/v1/objects")
                    .header(header::ORIGIN, "http://denied.example")
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert!(denied_preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
    }

    #[tokio::test]
    async fn multipart_aliases_ranges_and_custom_sql_failures_work() {
        let auth_tempdir = tempdir().expect("tempdir should create");
        let auth = AuthManager::load_or_create(Some(auth_tempdir.path()))
            .expect("auth manager should initialize");

        let mut config = test_config(
            vec!["*".to_string()],
            vec![CustomEndpoint {
                method: "GET".to_string(),
                path: "/api/v1/broken".to_string(),
                sql_query: "SELECT * FROM table_that_does_not_exist".to_string(),
            }],
        );
        config.schema_paths = vec![
            "schemas/tracks.schema.json".into(),
            "schemas/playlists.schema.json".into(),
            "schemas/media.schema.json".into(),
            "schemas/notes.schema.json".into(),
            "schemas/documents.schema.json".into(),
            "schemas/tasks.schema.json".into(),
            "schemas/reports.schema.json".into(),
        ];
        config.compatibility_routes = [
            "tracks",
            "playlists",
            "media",
            "notes",
            "documents",
            "tasks",
            "reports",
        ]
        .into_iter()
        .map(|collection| crate::config::CompatibilityRoute {
            alias: collection.to_string(),
            collection: collection.to_string(),
        })
        .collect();
        config
            .compatibility_routes
            .push(crate::config::CompatibilityRoute {
                alias: "song-library".to_string(),
                collection: "tracks".to_string(),
            });

        let storage_tempdir = tempdir().expect("storage tempdir should create");
        let mut schemas = HashMap::new();
        for collection in [
            "tracks",
            "playlists",
            "media",
            "notes",
            "documents",
            "tasks",
            "reports",
        ] {
            schemas.insert(
                collection.to_string(),
                StorageEngine::collection_schema_from_value(json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "type": "object",
                    "properties": {"name": {"type":"string"}},
                    "required": ["name"],
                    "additionalProperties": false,
                    "x-file-upload": true
                }))
                .expect("schema should compile"),
            );
        }
        let storage = StorageEngine::in_memory(schemas, storage_tempdir.path())
            .await
            .expect("storage should initialize");
        let router = build_router(&config, storage, auth.clone()).expect("router should build");
        let bearer = bearer_for(&auth, &config);

        let multipart_success = "--test\r\nContent-Disposition: form-data; name=\"metadata\"\r\n\r\n{\"name\":\"Track\"}\r\n--test\r\nContent-Disposition: form-data; name=\"payload\"; filename=\"track.mp3\"\r\nContent-Type: audio/mpeg\r\n\r\npayload-data\r\n--test--\r\n";
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/tracks")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "multipart/form-data; boundary=test")
                    .body(Body::from(multipart_success))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(response.status(), StatusCode::CREATED);
        let multipart_body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("multipart response body should be readable");
        let multipart_created: Value =
            serde_json::from_slice(&multipart_body).expect("multipart response should be JSON");
        let multipart_id = multipart_created["id"].to_string();
        let multipart_file = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri(format!(
                        "/api/tracks/{}/file",
                        multipart_id.trim_matches('"')
                    ))
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(multipart_file.status(), StatusCode::OK);
        assert_eq!(multipart_file.headers()[header::CONTENT_TYPE], "audio/mpeg");

        let missing_metadata = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/tracks")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "multipart/form-data; boundary=test")
                    .body(Body::from("--test\r\nContent-Disposition: form-data; name=\"file\"\r\n\r\ndata\r\n--test--\r\n"))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(missing_metadata.status(), StatusCode::BAD_REQUEST);

        let missing_file = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/tracks")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "multipart/form-data; boundary=test")
                    .body(Body::from("--test\r\nContent-Disposition: form-data; name=\"metadata\"\r\n\r\n{\"name\":\"NoFile\"}\r\n--test--\r\n"))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(missing_file.status(), StatusCode::BAD_REQUEST);

        let invalid_metadata = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/tracks")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .header(header::CONTENT_TYPE, "multipart/form-data; boundary=test")
                    .body(Body::from("--test\r\nContent-Disposition: form-data; name=\"metadata\"\r\n\r\n{bad\r\n--test\r\nContent-Disposition: form-data; name=\"file\"\r\n\r\ndata\r\n--test--\r\n"))
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(invalid_metadata.status(), StatusCode::BAD_REQUEST);

        for uri in [
            "/api/tracks",
            "/api/playlists",
            "/api/media",
            "/api/notes",
            "/api/documents",
            "/api/tasks",
            "/api/reports",
            "/api/song-library",
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(Method::GET)
                        .uri(uri)
                        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                        .body(Body::empty())
                        .expect("request should build"),
                )
                .await
                .expect("request should succeed");
            assert_eq!(response.status(), StatusCode::OK);
        }

        let broken_sql = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/broken")
                    .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(broken_sql.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let invalid_token = router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/v1/broken")
                    .header(header::AUTHORIZATION, "Bearer invalid.token.value")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");
        assert_eq!(invalid_token.status(), StatusCode::UNAUTHORIZED);
    }
}

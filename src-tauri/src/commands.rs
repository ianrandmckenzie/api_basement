use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::explorer::{ExplorerCatalogSnapshot, ExplorerState};
use crate::state::{DashboardSnapshot, DashboardState, SettingsSnapshot, SettingsState, TunnelRuntimeState};
use api_basement::workspace;
use api_basement::app_packs;
use api_basement::auth::AuthManager;
use api_basement::auth::AppToken;
use api_basement::config::AppConfig;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct PairingSnapshot {
    pub status: String,
    pub secret_path: String,
    pub setup_token: String,
    pub qr_svg: String,
    pub server_url: String,
    pub app_tokens: Vec<AppToken>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AiConfig {
    pub provider: String,
    pub api_key: String,
    pub base_url: String,
    pub model: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: "openai".to_string(),
            api_key: String::new(),
            base_url: "https://api.openai.com/v1".to_string(),
            model: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AiSnapshot {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub api_key_configured: bool,
    pub models: Vec<String>,
    pub status: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AiChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AiChatResponse {
    pub reply: String,
}

#[tauri::command]
pub fn dashboard_snapshot(state: State<'_, DashboardState>) -> DashboardSnapshot {
    state.snapshot()
}

#[tauri::command]
pub async fn data_explorer_snapshot(
    state: State<'_, ExplorerState>,
) -> Result<ExplorerCatalogSnapshot, String> {
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn data_explorer_create_record(
    state: State<'_, ExplorerState>,
    table_name: String,
    values: std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    state.create_record(&table_name, &values).await
}

#[tauri::command]
pub async fn data_explorer_update_record(
    state: State<'_, ExplorerState>,
    table_name: String,
    original_id: String,
    values: std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    state.update_record(&table_name, &original_id, &values).await
}

#[tauri::command]
pub async fn data_explorer_delete_record(
    state: State<'_, ExplorerState>,
    table_name: String,
    id: String,
) -> Result<(), String> {
    state.delete_record(&table_name, &id).await
}

#[tauri::command]
pub fn settings_snapshot(state: State<'_, SettingsState>) -> SettingsSnapshot {
    state.snapshot()
}

#[tauri::command]
pub async fn settings_pick_storage_directory() -> Result<Option<String>, String> {
    pick_storage_directory_with(|| {
        rfd::FileDialog::new()
            .set_title("Choose storage directory")
            .pick_folder()
    })
    .await
}

async fn pick_storage_directory_with<F>(picker: F) -> Result<Option<String>, String>
where
    F: FnOnce() -> Option<PathBuf> + Send + 'static,
{
    tokio::task::spawn_blocking(|| {
        picker()
            .map(|path| path.to_string_lossy().to_string())
    })
    .await
    .map_err(|error| error.to_string())
}

#[derive(Clone, Debug, Serialize)]
pub struct TunnelPresetSnapshot {
    pub mode: String,
    pub tailscale_hostname: Option<String>,
    pub cloudflared_token_configured: bool,
    pub status: String,
    pub external_url: Option<String>,
    pub details: String,
}

#[tauri::command]
pub async fn tunnel_preset_snapshot(
    state: State<'_, SettingsState>,
    dashboard: State<'_, DashboardState>,
) -> Result<TunnelPresetSnapshot, String> {
    let (config, _) = load_app_config_and_auth(state.project_root())?;
    let dashboard_snapshot = dashboard.snapshot();
    Ok(TunnelPresetSnapshot {
        mode: config.tunnel.mode.clone().unwrap_or_else(|| "lan".to_string()),
        tailscale_hostname: config.tunnel.tailscale_hostname.clone(),
        cloudflared_token_configured: config
            .tunnel
            .cloudflared_token
            .as_deref()
            .map(|token| !token.trim().is_empty())
            .unwrap_or(false),
        status: dashboard_snapshot.tunnel_status,
        external_url: dashboard_snapshot.tunnel_url,
        details: dashboard_snapshot.tunnel_details,
    })
}

#[tauri::command]
pub async fn tunnel_apply_preset(
    state: State<'_, SettingsState>,
    dashboard: State<'_, DashboardState>,
    runtime: State<'_, TunnelRuntimeState>,
    mode: String,
    tailscale_hostname: Option<String>,
    cloudflared_token: Option<String>,
) -> Result<TunnelPresetSnapshot, String> {
    let mode = mode.trim().to_ascii_lowercase();
    if !matches!(mode.as_str(), "lan" | "tailscale" | "cloudflared") {
        return Err("Unknown tunnel preset".to_string());
    }

    let config_path = state.project_root().join("cloud.config.json");
    let contents = std::fs::read_to_string(&config_path).map_err(|error| error.to_string())?;
    let mut value: Value =
        serde_json::from_str(&contents).map_err(|error| error.to_string())?;
    let mut config = AppConfig::load(&config_path).map_err(|error| error.to_string())?;

    config.tunnel.mode = Some(mode.clone());
    config.tunnel.tailscale_hostname = tailscale_hostname
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    config.tunnel.cloudflared_token = cloudflared_token
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if mode == "cloudflared" {
        config.tunnel.command = Some("cloudflared".to_string());
        config.tunnel.args = Vec::new();
    }

    if let Value::Object(map) = &mut value {
        let mut tunnel_value = map
            .get("tunnel")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        tunnel_value.insert("mode".to_string(), Value::String(mode.clone()));
        if let Some(hostname) = &config.tunnel.tailscale_hostname {
            tunnel_value.insert("tailscale_hostname".to_string(), Value::String(hostname.clone()));
        } else {
            tunnel_value.remove("tailscale_hostname");
        }
        if let Some(token) = &config.tunnel.cloudflared_token {
            tunnel_value.insert("cloudflared_token".to_string(), Value::String(token.clone()));
        } else {
            tunnel_value.remove("cloudflared_token");
        }
        if mode == "cloudflared" {
            tunnel_value.insert("command".to_string(), Value::String("cloudflared".to_string()));
            tunnel_value.insert("args".to_string(), Value::Array(Vec::new()));
        }
        map.insert("tunnel".to_string(), Value::Object(tunnel_value));
    }
    std::fs::write(
        &config_path,
        serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;

    dashboard.update(|snapshot| {
        snapshot.tunnel_status = "starting".to_string();
        snapshot.tunnel_details = format!("Starting {mode} tunnel");
        snapshot.tunnel_url = None;
    });

    let mut updates = runtime.replace(&config).await;
    let dashboard_watcher = dashboard.inner().clone();
    let fallback_backend = mode.clone();
    tokio::spawn(async move {
        loop {
            if updates.changed().await.is_err() {
                break;
            }
            let status = updates.borrow().clone();
            dashboard_watcher.update(|snapshot| {
                snapshot.tunnel_status = status
                    .as_ref()
                    .map(|status| status.state.clone())
                    .unwrap_or_else(|| "starting".to_string());
                snapshot.tunnel_url = status.as_ref().and_then(|status| status.external_url.clone());
                snapshot.tunnel_backend = status
                    .as_ref()
                    .map(|status| status.backend_label.clone())
                    .unwrap_or_else(|| fallback_backend.clone());
                snapshot.tunnel_details = status
                    .as_ref()
                    .map(|status| status.details.clone())
                    .unwrap_or_else(|| "waiting for tunnel backend".to_string());
            });
        }
    });

    let dashboard_snapshot = dashboard.snapshot();
    Ok(TunnelPresetSnapshot {
        mode,
        tailscale_hostname: config.tunnel.tailscale_hostname,
        cloudflared_token_configured: config
            .tunnel
            .cloudflared_token
            .as_deref()
            .map(|token| !token.trim().is_empty())
            .unwrap_or(false),
        status: dashboard_snapshot.tunnel_status,
        external_url: dashboard_snapshot.tunnel_url,
        details: dashboard_snapshot.tunnel_details,
    })
}

fn ai_config_path(root: &Path) -> PathBuf {
    root.join(".cloud-shell/ai.json")
}

fn read_ai_config(root: &Path) -> Result<AiConfig, String> {
    let path = ai_config_path(root);
    if !path.exists() {
        return Ok(AiConfig::default());
    }
    let contents = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    serde_json::from_str(&contents).map_err(|error| error.to_string())
}

fn write_ai_config(root: &Path, config: &AiConfig) -> Result<(), String> {
    let path = ai_config_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(config).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn normalized_provider_base_url(provider: &str, base_url: &str) -> String {
    match provider {
        "anthropic" => "https://api.anthropic.com".to_string(),
        "ollama" => base_url.trim_end_matches('/').to_string(),
        "openai-compatible" => base_url.trim_end_matches('/').to_string(),
        _ => "https://api.openai.com/v1".to_string(),
    }
}

#[tauri::command]
pub async fn ai_snapshot(state: State<'_, SettingsState>) -> Result<AiSnapshot, String> {
    let root = state.project_root();
    let config = read_ai_config(root)?;
    let models = fetch_ai_models(&config).await.unwrap_or_default();
    let status = if models.is_empty() {
        if config.provider == "ollama" {
            "No Ollama models available. Start Ollama or add a model.".to_string()
        } else if config.api_key.trim().is_empty() {
            "API key is required to discover models.".to_string()
        } else {
            "No models were returned by this provider.".to_string()
        }
    } else {
        format!("{} model(s) available.", models.len())
    };

    Ok(AiSnapshot {
        provider: config.provider,
        base_url: config.base_url,
        model: config.model,
        api_key_configured: !config.api_key.trim().is_empty(),
        models,
        status,
    })
}

#[tauri::command]
pub async fn ai_save_config(
    state: State<'_, SettingsState>,
    provider: String,
    base_url: String,
    api_key: String,
    model: String,
) -> Result<AiSnapshot, String> {
    let root = state.project_root();
    let mut existing = read_ai_config(root)?;
    let api_key = if api_key.trim().is_empty() {
        existing.api_key
    } else {
        api_key
    };
    let base_url = normalized_provider_base_url(&provider, &base_url);
    let config = AiConfig {
        provider: provider.clone(),
        api_key,
        base_url: base_url.clone(),
        model,
    };
    write_ai_config(root, &config)?;
    existing = config;

    let models = fetch_ai_models(&existing).await.unwrap_or_default();
    let status = if models.is_empty() {
        if provider == "ollama" {
            "No Ollama models available. Start Ollama or add a model.".to_string()
        } else if existing.api_key.trim().is_empty() {
            "API key is required to discover models.".to_string()
        } else {
            "No models were returned by this provider.".to_string()
        }
    } else {
        format!("{} model(s) available.", models.len())
    };

    Ok(AiSnapshot {
        provider,
        base_url,
        model: existing.model,
        api_key_configured: !existing.api_key.trim().is_empty(),
        models,
        status,
    })
}

async fn fetch_ai_models(config: &AiConfig) -> Result<Vec<String>, String> {
    let client = reqwest::Client::new();
    match config.provider.as_str() {
        "ollama" => {
            let url = format!("{}/api/tags", config.base_url.trim_end_matches('/'));
            let response = client
                .get(url)
                .send()
                .await
                .map_err(|error| error.to_string())?;
            let value: Value = response.json().await.map_err(|error| error.to_string())?;
            Ok(value
                .get("models")
                .and_then(Value::as_array)
                .map(|models| {
                    models
                        .iter()
                        .filter_map(|model| model.get("name").and_then(Value::as_str))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default())
        }
        "anthropic" => {
            if config.api_key.trim().is_empty() {
                return Ok(Vec::new());
            }
            let response = client
                .get(format!(
                    "{}/v1/models",
                    config.base_url.trim_end_matches('/')
                ))
                .header("x-api-key", &config.api_key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await
                .map_err(|error| error.to_string())?;
            let value: Value = response.json().await.map_err(|error| error.to_string())?;
            Ok(value
                .get("data")
                .and_then(Value::as_array)
                .map(|models| {
                    models
                        .iter()
                        .filter_map(|model| model.get("id").and_then(Value::as_str))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default())
        }
        "openai" | "openai-compatible" => {
            if config.api_key.trim().is_empty() {
                return Ok(Vec::new());
            }
            let url = format!("{}/models", config.base_url.trim_end_matches('/'));
            let response = client
                .get(url)
                .bearer_auth(&config.api_key)
                .send()
                .await
                .map_err(|error| error.to_string())?;
            let value: Value = response.json().await.map_err(|error| error.to_string())?;
            Ok(value
                .get("data")
                .and_then(Value::as_array)
                .map(|models| {
                    models
                        .iter()
                        .filter_map(|model| model.get("id").and_then(Value::as_str))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default())
        }
        _ => Ok(Vec::new()),
    }
}

#[tauri::command]
pub async fn ai_chat(
    state: State<'_, SettingsState>,
    messages: Vec<AiChatMessage>,
) -> Result<AiChatResponse, String> {
    let root = state.project_root();
    let config = read_ai_config(root)?;
    if config.model.trim().is_empty() {
        return Err("Select an AI model first.".to_string());
    }
    if config.provider != "ollama" && config.api_key.trim().is_empty() {
        return Err("Add an API key for the selected provider.".to_string());
    }

    let mut documentation = String::new();
    for message in messages.iter().rev() {
        if message.role != "user" {
            continue;
        }
        for token in message.content.split_whitespace().take(80) {
            let candidate = token.trim_matches(|character: char| {
                matches!(character, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']' | ',' | ';')
            });
            if !candidate.starts_with("http://") && !candidate.starts_with("https://") {
                continue;
            }
            let client = reqwest::Client::new();
            if let Ok(response) = client.get(candidate).send().await {
                if let Ok(text) = response.text().await {
                    let snippet: String = text.chars().take(100_000).collect();
                    documentation.push_str(&format!("\n\nDOCUMENTATION FROM {candidate}:\n{snippet}"));
                }
            }
        }
        break;
    }

    let mut app_context = String::new();
    if let Ok(contents) = std::fs::read_to_string(root.join("cloud.config.json")) {
        app_context.push_str(&format!("\ncloud.config.json:\n{contents}"));
    }
    if let Ok(readme) = std::fs::read_to_string(root.join("README.md")) {
        app_context.push_str(&format!("\nREADME.md:\n{}", readme.chars().take(20_000).collect::<String>()));
    }
    if let Ok(entries) = std::fs::read_dir(root.join("schemas")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) == Some("json") {
                if let Ok(contents) = std::fs::read_to_string(&path) {
                    app_context.push_str(&format!(
                        "\nSCHEMA {}:\n{}",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        contents
                    ));
                }
            }
        }
    }

    let system = format!(
        "You are the api_basement no-code setup assistant. Help the user style the app, design JSON Schemas, choose App Packs, and understand what api_basement can and cannot do. Keep responses practical and local-first. When designing a schema, inspect the user's use case and API documentation, then return a proposed complete JSON Schema in a single fenced ```json block. Include stable id/name fields only when useful, preserve unknown future fields with additionalProperties=true unless the user asks for strict validation, and use clear type/formats. Explain assumptions briefly and ask a focused clarifying question before proposing if key fields or relationships are unclear. Never invent API routes or features that are not supported. The user will accept or deny each proposal in the interface; do not claim a schema is applied. Use the app context below.{}\n{}",
        app_context,
        documentation
    );

    let reply = match config.provider.as_str() {
        "anthropic" => ai_chat_anthropic(&config, &system, &messages).await?,
        "ollama" => ai_chat_ollama(&config, &system, &messages).await?,
        "openai" | "openai-compatible" => ai_chat_openai(&config, &system, &messages).await?,
        _ => return Err("Unknown AI provider.".to_string()),
    };
    Ok(AiChatResponse { reply })
}

async fn ai_chat_openai(
    config: &AiConfig,
    system: &str,
    messages: &[AiChatMessage],
) -> Result<String, String> {
    let mut request_messages = vec![serde_json::json!({"role":"system","content":system})];
    for message in messages {
        if message.role == "user" || message.role == "assistant" {
            request_messages.push(serde_json::json!({
                "role": message.role,
                "content": message.content
            }));
        }
    }
    let response = reqwest::Client::new()
        .post(format!("{}/chat/completions", config.base_url.trim_end_matches('/')))
        .bearer_auth(&config.api_key)
        .json(&serde_json::json!({
            "model": config.model,
            "messages": request_messages,
            "temperature": 0.2
        }))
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

async fn ai_chat_anthropic(
    config: &AiConfig,
    system: &str,
    messages: &[AiChatMessage],
) -> Result<String, String> {
    let request_messages: Vec<Value> = messages
        .iter()
        .filter(|message| message.role == "user" || message.role == "assistant")
        .map(|message| serde_json::json!({"role":message.role,"content":message.content}))
        .collect();
    let response = reqwest::Client::new()
        .post(format!(
            "{}/v1/messages",
            config.base_url.trim_end_matches('/')
        ))
        .header("x-api-key", &config.api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": config.model,
            "max_tokens": 4096,
            "system": system,
            "messages": request_messages
        }))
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

async fn ai_chat_ollama(
    config: &AiConfig,
    system: &str,
    messages: &[AiChatMessage],
) -> Result<String, String> {
    let mut request_messages = vec![serde_json::json!({"role":"system","content":system})];
    for message in messages {
        if message.role == "user" || message.role == "assistant" {
            request_messages.push(serde_json::json!({
                "role": message.role,
                "content": message.content
            }));
        }
    }
    let response = reqwest::Client::new()
        .post(format!("{}/api/chat", config.base_url.trim_end_matches('/')))
        .json(&serde_json::json!({
            "model": config.model,
            "messages": request_messages,
            "stream": false
        }))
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

#[tauri::command]
pub async fn ai_apply_suggested_schema(
    state: State<'_, SettingsState>,
    explorer: State<'_, ExplorerState>,
    name: String,
    schema_json: String,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Schema name cannot be empty".to_string());
    }
    let value: Value =
        serde_json::from_str(&schema_json).map_err(|error| error.to_string())?;
    if value.get("type").and_then(Value::as_str) != Some("object") {
        return Err("Suggested schema must be a JSON object schema.".to_string());
    }
    if value.get("properties").and_then(Value::as_object).is_none() {
        return Err("Suggested schema must define a properties object.".to_string());
    }
    let file_name = schema_file_name(name)?;
    let relative_path = format!("schemas/{file_name}");
    let absolute_path = resolve_relative_path(state.project_root(), &relative_path)?;
    if let Some(parent) = absolute_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    backup_schema_file(state.project_root(), &relative_path, &absolute_path)?;
    std::fs::write(
        &absolute_path,
        serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    update_schema_paths(&state, |paths| {
        if !paths.iter().any(|path| path == &relative_path) {
            paths.push(relative_path.clone());
        }
    })?;
    explorer
        .reload_collection(state.project_root(), &relative_path)
        .await?;
    Ok(relative_path)
}

#[tauri::command]
pub async fn settings_complete_onboarding(
    state: State<'_, SettingsState>,
    name: String,
    primary_color: String,
    storage_dir: String,
    pack_ids: Vec<String>,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Project name cannot be empty".to_string());
    }
    if storage_dir.trim().is_empty() {
        return Err("Storage directory cannot be empty".to_string());
    }

    let root = state.project_root();
    let config_path = root.join("cloud.config.json");
    let mut config_value = if config_path.exists() {
        let contents = std::fs::read_to_string(&config_path).map_err(|error| error.to_string())?;
        serde_json::from_str::<serde_json::Value>(&contents).map_err(|error| error.to_string())?
    } else {
        serde_json::json!({
            "branding": {"name":"api_basement","primary_color":"#0ea5e9","logo_path":"assets/logo.svg"},
            "custom_css_path":"styles/custom.css",
            "schema_paths":[],
            "custom_endpoints":[],
            "app_packs":[],
            "compatibility_routes":[],
            "cors_origins":[
                "http://localhost:3000","http://127.0.0.1:3000",
                "http://localhost:5173","http://127.0.0.1:5173",
                "tauri://localhost","http://tauri.localhost"
            ],
            "tunnel":{"mode":"lan"}
        })
    };

    if let serde_json::Value::Object(map) = &mut config_value {
        map.insert(
            "branding".to_string(),
            serde_json::json!({
                "name": name,
                "primary_color": primary_color,
                "logo_path": "assets/logo.svg"
            }),
        );
        map.insert(
            "storage_dir".to_string(),
            serde_json::Value::String(storage_dir.trim().to_string()),
        );
    }

    let storage_path = if Path::new(storage_dir.trim()).is_absolute() {
        PathBuf::from(storage_dir.trim())
    } else {
        root.join(storage_dir.trim())
    };
    std::fs::create_dir_all(&storage_path).map_err(|error| error.to_string())?;

    std::fs::write(
        &config_path,
        serde_json::to_string_pretty(&config_value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;

    for pack_id in pack_ids {
        let _ = install_app_pack(root, &pack_id)?;
    }

    refresh_schema_paths_from_cloud_config(&state)?;

    let marker_dir = root.join(".cloud-shell");
    std::fs::create_dir_all(&marker_dir).map_err(|error| error.to_string())?;
    std::fs::write(
        marker_dir.join("onboarding.json"),
        serde_json::json!({"completed":true}).to_string(),
    )
    .map_err(|error| error.to_string())?;

    state.complete_onboarding();
    Ok(())
}

#[tauri::command]
pub async fn settings_read_file(
    state: State<'_, SettingsState>,
    relative_path: String,
) -> Result<String, String> {
    let path = resolve_relative_path(state.project_root(), &relative_path)?;
    std::fs::read_to_string(&path).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn settings_write_file(
    state: State<'_, SettingsState>,
    relative_path: String,
    contents: String,
) -> Result<(), String> {
    let path = resolve_relative_path(state.project_root(), &relative_path)?;

    backup_schema_file(state.project_root(), &relative_path, &path)?;
    std::fs::write(&path, contents).map_err(|error| error.to_string())?;

    if relative_path == state.snapshot().cloud_config_path {
        refresh_schema_paths_from_cloud_config(&state)?;
    }

    Ok(())
}

#[tauri::command]
pub async fn settings_create_schema(
    state: State<'_, SettingsState>,
    schema_name: String,
) -> Result<String, String> {
    let file_name = schema_file_name(&schema_name)?;
    let relative_path = format!("schemas/{file_name}");
    let absolute_path = resolve_relative_path(state.project_root(), &relative_path)?;

    if absolute_path.exists() {
        return Err(format!("schema '{relative_path}' already exists"));
    }

    let title = schema_title_from_name(&schema_name);
    let schema = serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": title,
        "x-schema-version": 1,
        "type": "object",
        "properties": {
            "id": { "type": "string" },
            "name": { "type": "string" }
        },
        "required": ["id", "name"],
        "additionalProperties": false
    });

    std::fs::write(&absolute_path, serde_json::to_string_pretty(&schema).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;

    update_schema_paths(&state, |paths| {
        if !paths.iter().any(|path| path == &relative_path) {
            paths.push(relative_path.clone());
        }
    })?;

    Ok(relative_path)
}

#[tauri::command]
pub async fn settings_install_app_pack(
    state: State<'_, SettingsState>,
    pack_id: String,
) -> Result<Vec<String>, String> {
    let created = install_app_pack(state.project_root(), &pack_id)?;
    let mut schema_paths = state.snapshot().schema_paths;
    for relative_path in &created {
        if !schema_paths.iter().any(|path| path == relative_path) {
            schema_paths.push(relative_path.clone());
        }
    }
    state.update_schema_paths(schema_paths);
    Ok(created)
}

#[tauri::command]
pub async fn settings_list_app_packs(
    state: State<'_, SettingsState>,
) -> Result<Vec<api_basement::app_packs::AppPack>, String> {
    let folder = app_packs::app_packs_dir(state.project_root());
    app_packs::list_app_packs(&folder).map_err(|error| error.to_string())
}

fn install_app_pack(root: &Path, pack_id: &str) -> Result<Vec<String>, String> {
    let pack = app_packs::app_pack(&app_packs::app_packs_dir(root), pack_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("unknown app pack '{pack_id}'"))?;
    let schemas_dir = root.join("schemas");
    std::fs::create_dir_all(&schemas_dir).map_err(|error| error.to_string())?;

    let config_path = root.join("cloud.config.json");
    let mut config_value = if config_path.exists() {
        let contents = std::fs::read_to_string(&config_path).map_err(|error| error.to_string())?;
        serde_json::from_str::<serde_json::Value>(&contents)
            .map_err(|error| error.to_string())?
    } else {
        serde_json::json!({
            "branding": {
                "name": "api_basement",
                "primary_color": "#0ea5e9",
                "logo_path": "assets/logo.svg"
            },
            "custom_css_path": "styles/custom.css",
            "schema_paths": [],
            "custom_endpoints": [],
            "app_packs": [],
            "compatibility_routes": [],
            "cors_origins": [
                "http://localhost:3000",
                "http://127.0.0.1:3000",
                "http://localhost:5173",
                "http://127.0.0.1:5173",
                "tauri://localhost",
                "http://tauri.localhost"
            ],
            "tunnel": {"mode": "lan"}
        })
    };

    let mut created_paths = Vec::new();
    let mut schema_paths = config_value
        .get("schema_paths")
        .and_then(serde_json::Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    for collection in pack.collections {
        let relative_path = format!("schemas/{}.schema.json", collection.name);
        let absolute_path = root.join(&relative_path);
        if !absolute_path.exists() {
            std::fs::write(
                &absolute_path,
                serde_json::to_string_pretty(&collection.schema)
                    .map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            created_paths.push(relative_path.clone());
        }
        if !schema_paths.iter().any(|path| path == &relative_path) {
            schema_paths.push(relative_path);
        }
    }

    if let serde_json::Value::Object(map) = &mut config_value {
        map.insert(
            "schema_paths".to_string(),
            serde_json::Value::Array(
                schema_paths
                    .iter()
                    .cloned()
                    .map(serde_json::Value::String)
                    .collect(),
            ),
        );

        let mut app_packs = map
            .get("app_packs")
            .and_then(serde_json::Value::as_array)
            .map(|packs| {
                packs
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if !app_packs.iter().any(|installed| installed == pack_id) {
            app_packs.push(pack_id.to_string());
        }
        map.insert(
            "app_packs".to_string(),
            serde_json::Value::Array(
                app_packs
                    .iter()
                    .cloned()
                    .map(serde_json::Value::String)
                    .collect(),
            ),
        );

        let mut compatibility_routes = map
            .get("compatibility_routes")
            .and_then(serde_json::Value::as_array)
            .map(|routes| {
                routes
                    .iter()
                    .filter_map(|route| {
                        route
                            .as_object()
                            .and_then(|object| {
                                Some((
                                    object.get("alias")?.as_str()?.to_string(),
                                    object.get("collection")?.as_str()?.to_string(),
                                ))
                            })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for route in pack.compatibility_routes {
            if !compatibility_routes
                .iter()
                .any(|(existing_alias, existing_collection)| {
                    existing_alias == &route.alias && existing_collection == &route.collection
                })
            {
                compatibility_routes.push((route.alias.clone(), route.collection.clone()));
            }
        }
        map.insert(
            "compatibility_routes".to_string(),
            serde_json::Value::Array(
                compatibility_routes
                    .iter()
                    .map(|(alias, collection)| {
                        serde_json::json!({"alias": alias, "collection": collection})
                    })
                    .collect(),
            ),
        );
    }
    std::fs::write(
        &config_path,
        serde_json::to_string_pretty(&config_value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;

    Ok(created_paths)
}

#[tauri::command]
pub async fn settings_delete_schema(
    state: State<'_, SettingsState>,
    relative_path: String,
) -> Result<(), String> {
    let path = resolve_relative_path(state.project_root(), &relative_path)?;

    backup_schema_file(state.project_root(), &relative_path, &path)?;

    if path.exists() {
        std::fs::remove_file(&path).map_err(|error| error.to_string())?;
    }

    update_schema_paths(&state, |paths| {
        paths.retain(|path| path != &relative_path);
    })?;

    Ok(())
}

#[tauri::command]
pub async fn settings_export_workspace_snapshot(
    state: State<'_, SettingsState>,
) -> Result<String, String> {
    let snapshot_path = workspace::export_workspace_snapshot(state.project_root())
        .map_err(|error| error.to_string())?;
    snapshot_path
        .strip_prefix(state.project_root())
        .map(|path| path.to_string_lossy().to_string())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn settings_restore_workspace_snapshot(
    state: State<'_, SettingsState>,
    snapshot_path: String,
) -> Result<(), String> {
    let path = resolve_snapshot_path(state.project_root(), &snapshot_path)?;

    workspace::restore_workspace_snapshot(state.project_root(), &path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn settings_restore_schema_version(
    state: State<'_, SettingsState>,
    relative_path: String,
) -> Result<String, String> {
    let path = resolve_relative_path(state.project_root(), &relative_path)?;
    let history_dir = schema_history_dir(state.project_root(), &relative_path);

    if !history_dir.exists() {
        return Err(format!("no saved versions found for '{relative_path}'"));
    }

    let mut backups = std::fs::read_dir(&history_dir)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .collect::<Vec<_>>();

    backups.sort_by_key(|entry| entry.file_name());

    let latest = backups
        .pop()
        .ok_or_else(|| format!("no saved versions found for '{relative_path}'"))?;

    let contents = std::fs::read_to_string(latest.path()).map_err(|error| error.to_string())?;
    std::fs::write(&path, contents).map_err(|error| error.to_string())?;

    Ok(format!("restored {}", latest.path().display()))
}

#[tauri::command]
pub async fn auth_pairing_snapshot(
    state: State<'_, SettingsState>,
) -> Result<PairingSnapshot, String> {
    let (config, auth_manager) = load_app_config_and_auth(state.project_root())?;
    let setup_token = auth_manager.sign_setup_token(&config);

    Ok(PairingSnapshot {
        status: "Pairing secret ready".to_string(),
        secret_path: auth_manager.secret_path().to_string_lossy().to_string(),
        qr_svg: auth_manager.setup_qr_svg(&setup_token),
        server_url: pairing_server_url(&config),
        setup_token,
        app_tokens: auth_manager.list_app_tokens().map_err(|error| error.to_string())?,
    })
}

#[tauri::command]
pub async fn auth_reissue_pairing_token(
    state: State<'_, SettingsState>,
) -> Result<PairingSnapshot, String> {
    let (config, mut auth_manager) = load_app_config_and_auth(state.project_root())?;
    auth_manager.rotate_secret().map_err(|error| error.to_string())?;
    let setup_token = auth_manager.sign_setup_token(&config);

    Ok(PairingSnapshot {
        status: "Pairing secret rotated; old tokens are invalidated".to_string(),
        secret_path: auth_manager.secret_path().to_string_lossy().to_string(),
        qr_svg: auth_manager.setup_qr_svg(&setup_token),
        server_url: pairing_server_url(&config),
        setup_token,
        app_tokens: auth_manager.list_app_tokens().map_err(|error| error.to_string())?,
    })
}

#[tauri::command]
pub async fn auth_issue_app_token(
    state: State<'_, SettingsState>,
    name: String,
) -> Result<PairingSnapshot, String> {
    let (config, auth_manager) = load_app_config_and_auth(state.project_root())?;
    let name = name.trim();
    if name.is_empty() {
        return Err("App name cannot be empty".to_string());
    }
    let (setup_token, _) = auth_manager
        .issue_app_token(name, &config)
        .map_err(|error| error.to_string())?;

    Ok(PairingSnapshot {
        status: format!("Issued token for {name}"),
        secret_path: auth_manager.secret_path().to_string_lossy().to_string(),
        qr_svg: auth_manager.setup_qr_svg(&setup_token),
        server_url: pairing_server_url(&config),
        setup_token,
        app_tokens: auth_manager.list_app_tokens().map_err(|error| error.to_string())?,
    })
}

#[tauri::command]
pub async fn auth_revoke_app_token(
    state: State<'_, SettingsState>,
    token_id: String,
) -> Result<PairingSnapshot, String> {
    let (config, auth_manager) = load_app_config_and_auth(state.project_root())?;
    auth_manager
        .revoke_app_token(&token_id)
        .map_err(|error| error.to_string())?;
    let setup_token = auth_manager.sign_setup_token(&config);

    Ok(PairingSnapshot {
        status: "App token revoked".to_string(),
        secret_path: auth_manager.secret_path().to_string_lossy().to_string(),
        qr_svg: auth_manager.setup_qr_svg(&setup_token),
        server_url: pairing_server_url(&config),
        setup_token,
        app_tokens: auth_manager.list_app_tokens().map_err(|error| error.to_string())?,
    })
}

fn pairing_server_url(config: &AppConfig) -> String {
    let domain = config.tunnel_domain();
    let subdomain = config.tunnel_subdomain();
    if domain != "localhost" && domain != "cloud-shell.dev" && domain != "your-domain.com" {
        return format!("https://{subdomain}.{domain}");
    }
    "http://localhost:3000".to_string()
}

fn resolve_relative_path(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let candidate = Path::new(relative_path);

    if candidate.is_absolute() {
        return Err("absolute paths are not allowed".to_string());
    }

    if candidate.components().any(|component| {
        matches!(component, std::path::Component::ParentDir | std::path::Component::Prefix(_) | std::path::Component::RootDir)
    }) {
        return Err("path escapes project root".to_string());
    }

    let resolved = root.join(candidate);

    Ok(resolved)
}

fn resolve_snapshot_path(root: &Path, snapshot_path: &str) -> Result<PathBuf, String> {
    let candidate = Path::new(snapshot_path);
    if candidate
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err("snapshot path escapes project root".to_string());
    }

    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };

    if !resolved.starts_with(root) {
        return Err("snapshot path escapes project root".to_string());
    }

    Ok(resolved)
}

fn load_app_config_and_auth(root: &Path) -> Result<(AppConfig, AuthManager), String> {
    let config_path = root.join("cloud.config.json");
    let config = AppConfig::load(&config_path).map_err(|error| error.to_string())?;
    let auth_manager = AuthManager::load_or_create(Some(root)).map_err(|error| error.to_string())?;

    Ok((config, auth_manager))
}

fn backup_schema_file(root: &Path, relative_path: &str, live_path: &Path) -> Result<(), String> {
    if !relative_path.starts_with("schemas/") || !live_path.exists() {
        return Ok(());
    }

    let history_dir = schema_history_dir(root, relative_path);
    std::fs::create_dir_all(&history_dir).map_err(|error| error.to_string())?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_millis();
    let snapshot_path = history_dir.join(format!("{timestamp}.json"));

    std::fs::copy(live_path, snapshot_path).map_err(|error| error.to_string())?;
    Ok(())
}

fn schema_history_dir(root: &Path, relative_path: &str) -> PathBuf {
    let sanitized = relative_path
        .strip_prefix("schemas/")
        .unwrap_or(relative_path)
        .replace('/', "__");

    root.join(".cloud-shell/schema-history").join(sanitized)
}

fn refresh_schema_paths_from_cloud_config(state: &SettingsState) -> Result<(), String> {
    let snapshot = state.snapshot();
    let path = resolve_relative_path(state.project_root(), &snapshot.cloud_config_path)?;
    let contents = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&contents).map_err(|error| error.to_string())?;
    let schema_paths = value
        .get("schema_paths")
        .and_then(serde_json::Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(|path| path.to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    state.update_schema_paths(schema_paths);
    Ok(())
}

fn update_schema_paths<F>(state: &SettingsState, update: F) -> Result<(), String>
where
    F: FnOnce(&mut Vec<String>),
{
    let snapshot = state.snapshot();
    let mut paths = snapshot.schema_paths.clone();
    update(&mut paths);

    let path = resolve_relative_path(state.project_root(), &snapshot.cloud_config_path)?;
    let contents = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let mut value: serde_json::Value = serde_json::from_str(&contents).map_err(|error| error.to_string())?;

    if let serde_json::Value::Object(map) = &mut value {
        map.insert(
            "schema_paths".to_string(),
            serde_json::Value::Array(paths.iter().cloned().map(serde_json::Value::String).collect()),
        );
    }

    std::fs::write(&path, serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;

    state.update_schema_paths(paths);
    Ok(())
}

fn schema_file_name(schema_name: &str) -> Result<String, String> {
    let trimmed = schema_name.trim();
    if trimmed.is_empty() {
        return Err("schema name cannot be empty".to_string());
    }

    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("schema name cannot contain path separators".to_string());
    }

    let normalized = trimmed
        .chars()
        .map(|character| match character {
            ' ' | '-' => '_',
            other if other.is_ascii_alphanumeric() || other == '_' => other,
            _ => '_',
        })
        .collect::<String>()
        .to_lowercase();

    Ok(format!("{normalized}.schema.json"))
}

fn schema_title_from_name(schema_name: &str) -> String {
    schema_name
        .split(|character: char| character == '_' || character == '-' || character.is_whitespace())
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            let mut chars = segment.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tauri::Manager;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    static TEST_ROOT_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_root() -> PathBuf {
        let unique = TEST_ROOT_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "api-basement-app-pack-{}-{unique}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn prepare_test_app_pack(root: &Path) {
        let folder = root.join("app_packs");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("fixture.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "id": "fixture",
                "name": "Fixture Pack",
                "description": "Test fixture",
                "collections": [
                    {
                        "name": "tracks",
                        "schema": {
                            "$schema": "https://json-schema.org/draft/2020-12/schema",
                            "title": "Tracks",
                            "type": "object",
                            "properties": {"name":{"type":"string"}},
                            "required":["name"],
                            "additionalProperties":true,
                            "x-file-upload":true
                        }
                    },
                    {
                        "name": "playlists",
                        "schema": {
                            "$schema": "https://json-schema.org/draft/2020-12/schema",
                            "title": "Playlists",
                            "type": "object",
                            "properties": {"name":{"type":"string"}},
                            "required":["name"],
                            "additionalProperties":true,
                            "x-file-upload":false
                        }
                    }
                ],
                "compatibility_routes": [
                    {"alias":"tracks","collection":"tracks"},
                    {"alias":"playlists","collection":"playlists"}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
    }

    fn prepare_workspace(root: &Path) -> SettingsState {
        std::fs::create_dir_all(root.join("styles")).unwrap();
        std::fs::create_dir_all(root.join("schemas")).unwrap();
        std::fs::write(
            root.join("styles/custom.css"),
            ":root { --accent: #0ea5e9; }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("cloud.config.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "branding":{"name":"Test App","primary_color":"#0ea5e9","logo_path":"assets/logo.svg"},
                "custom_css_path":"styles/custom.css",
                "schema_paths":[],
                "custom_endpoints":[],
                "app_packs":[],
                "compatibility_routes":[],
                "cors_origins":[],
                "tunnel":{"mode":"lan","domain":"localhost","subdomain":"test"}
            }))
            .unwrap(),
        )
        .unwrap();
        let config = AppConfig::load(&root.join("cloud.config.json")).unwrap();
        SettingsState::new(root.to_path_buf(), &config, true)
    }

    fn dashboard_state(root: &Path) -> DashboardState {
        DashboardState::new(
            "Test App".to_string(),
            "#0ea5e9".to_string(),
            root.join("styles/custom.css"),
            "fallback".to_string(),
        )
    }

    async fn explorer_state(root: &Path) -> ExplorerState {
        std::fs::write(
            root.join("schemas/items.schema.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "title":"Items",
                "type":"object",
                "properties":{
                    "id":{"type":"string"},
                    "name":{"type":"string"}
                },
                "required":["name"],
                "additionalProperties":true
            }))
            .unwrap(),
        )
        .unwrap();
        let config_path = root.join("cloud.config.json");
        let mut value: Value =
            serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
        value["schema_paths"] = serde_json::json!(["schemas/items.schema.json"]);
        std::fs::write(
            &config_path,
            serde_json::to_string_pretty(&value).unwrap(),
        )
        .unwrap();
        ExplorerState::initialize(AppConfig::load(&config_path).unwrap(), root.to_path_buf())
            .await
            .unwrap()
    }

    async fn mock_http_server(
        status: &str,
        body: Value,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let status = status.to_string();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            let expected_length = loop {
                let read = stream.read(&mut buffer).await.unwrap();
                if read == 0 {
                    break request.len();
                }
                request.extend_from_slice(&buffer[..read]);
                if let Some(header_end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..header_end + 4]);
                    let content_length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    break header_end + 4 + content_length;
                }
            };
            while request.len() < expected_length {
                let read = stream.read(&mut buffer).await.unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
            }
            let body = body.to_string();
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&request).into_owned()
        });
        (format!("http://{address}"), task)
    }

    #[test]
    fn app_pack_installer_creates_schemas_and_config_paths() {
        let root = test_root();
        prepare_test_app_pack(&root);
        let created = install_app_pack(&root, "fixture").expect("fixture pack should install");

        assert_eq!(
            created,
            vec![
                "schemas/tracks.schema.json".to_string(),
                "schemas/playlists.schema.json".to_string()
            ]
        );
        assert!(root.join("schemas/tracks.schema.json").exists());
        assert!(root.join("schemas/playlists.schema.json").exists());

        let config: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(root.join("cloud.config.json")).unwrap(),
        )
        .unwrap();
        let paths = config["schema_paths"].as_array().unwrap();
        assert!(paths
            .iter()
            .any(|path| path.as_str() == Some("schemas/tracks.schema.json")));
        assert!(paths
            .iter()
            .any(|path| path.as_str() == Some("schemas/playlists.schema.json")));
        assert!(config["app_packs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|pack| pack.as_str() == Some("fixture")));
        assert!(config["compatibility_routes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|route| route["alias"].as_str() == Some("tracks")
                && route["collection"].as_str() == Some("tracks")));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn app_pack_installer_preserves_existing_schema() {
        let root = test_root();
        prepare_test_app_pack(&root);
        std::fs::create_dir_all(root.join("schemas")).unwrap();
        let existing = root.join("schemas/tracks.schema.json");
        std::fs::write(&existing, r#"{"title":"Custom Tracks"}"#).unwrap();

        let created = install_app_pack(&root, "fixture").expect("fixture pack should install");
        assert!(!created
            .iter()
            .any(|path| path == "schemas/tracks.schema.json"));
        assert_eq!(
            std::fs::read_to_string(existing).unwrap(),
            r#"{"title":"Custom Tracks"}"#
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn app_pack_installer_rejects_unknown_pack() {
        let root = test_root();
        let error = install_app_pack(&root, "unknown").expect_err("unknown pack should fail");
        assert!(error.contains("unknown app pack"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn pairing_server_url_is_environment_aware() {
        let config = AppConfig {
            branding: api_basement::config::Branding {
                name: "Test".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![],
            storage_dir: None,
            custom_endpoints: vec![],
            tunnel: api_basement::config::TunnelSettings {
                domain: Some("localhost".to_string()),
                subdomain: Some("test".to_string()),
                ..Default::default()
            },
            cors_origins: vec![],
            app_packs: vec![],
            compatibility_routes: vec![],
        };
        assert_eq!(pairing_server_url(&config), "http://localhost:3000");

        let mut public_config = config;
        public_config.tunnel.domain = Some("example.com".to_string());
        public_config.tunnel.subdomain = Some("home".to_string());
        assert_eq!(
            pairing_server_url(&public_config),
            "https://home.example.com"
        );
    }

    #[test]
    fn ai_config_round_trips_without_changing_key() {
        let root = test_root();
        let initial = AiConfig {
            provider: "ollama".to_string(),
            api_key: String::new(),
            base_url: "http://127.0.0.1:11434".to_string(),
            model: "llama3.2".to_string(),
        };
        write_ai_config(&root, &initial).unwrap();
        assert_eq!(read_ai_config(&root).unwrap().model, "llama3.2");
        assert_eq!(read_ai_config(&root).unwrap().provider, "ollama");

        let updated = AiConfig {
            provider: "openai".to_string(),
            api_key: "test-key".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            model: "gpt-4o-mini".to_string(),
        };
        write_ai_config(&root, &updated).unwrap();
        let loaded = read_ai_config(&root).unwrap();
        assert_eq!(loaded.api_key, "test-key");
        assert_eq!(loaded.model, "gpt-4o-mini");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn provider_base_urls_are_normalized() {
        assert_eq!(
            normalized_provider_base_url("ollama", "http://127.0.0.1:11434/"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            normalized_provider_base_url("anthropic", "anything"),
            "https://api.anthropic.com"
        );
        assert_eq!(
            normalized_provider_base_url("openai-compatible", "http://localhost:8080/v1/"),
            "http://localhost:8080/v1"
        );
    }

    #[test]
    fn schema_names_and_titles_are_normalized() {
        assert_eq!(
            schema_file_name("My Tasks").unwrap(),
            "my_tasks.schema.json"
        );
        assert_eq!(schema_title_from_name("my_tasks"), "My Tasks");
        assert_eq!(
            schema_file_name("  Release Notes!!!  ").unwrap(),
            "release_notes___.schema.json"
        );
        assert_eq!(schema_title_from_name("  mixed-CASE_title  "), "Mixed Case Title");
        assert!(schema_file_name("   ").is_err());
        assert!(schema_file_name("../bad").is_err());
        assert!(schema_file_name(r"nested\bad").is_err());
    }

    #[test]
    fn relative_paths_resolve_only_within_project_root() {
        let root = test_root();
        std::fs::create_dir_all(root.join("schemas")).unwrap();

        assert_eq!(
            resolve_relative_path(&root, "schemas/items.schema.json").unwrap(),
            root.join("schemas/items.schema.json")
        );
        assert!(resolve_relative_path(&root, "../cloud.config.json").is_err());
        assert!(resolve_relative_path(&root, "schemas/../../outside").is_err());
        assert!(resolve_relative_path(&root, "/tmp/items.schema.json").is_err());
    }

    #[test]
    fn snapshot_paths_accept_absolute_and_relative_paths_inside_root() {
        let root = test_root();
        let relative = root.join(".cloud-shell/snapshots/example.json");
        let absolute = root.join("backup.json");

        assert_eq!(
            resolve_snapshot_path(&root, ".cloud-shell/snapshots/example.json").unwrap(),
            relative
        );
        assert_eq!(
            resolve_snapshot_path(&root, absolute.to_str().unwrap()).unwrap(),
            absolute
        );
        assert!(resolve_snapshot_path(&root, "../outside.json").is_err());
        assert!(resolve_snapshot_path(&root, "/tmp/outside.json").is_err());
    }

    #[test]
    fn schema_history_paths_flatten_nested_schema_names() {
        let root = test_root();
        assert_eq!(
            schema_history_dir(&root, "schemas/nested/items.schema.json"),
            root.join(".cloud-shell/schema-history/nested__items.schema.json")
        );
        assert_eq!(
            schema_history_dir(&root, "other/items.schema.json"),
            root.join(".cloud-shell/schema-history/other__items.schema.json")
        );
    }

    #[test]
    fn backup_schema_file_creates_a_timestamped_json_copy() {
        let root = test_root();
        let schema_path = root.join("schemas/items.schema.json");
        std::fs::create_dir_all(schema_path.parent().unwrap()).unwrap();
        std::fs::write(&schema_path, r#"{"title":"Items"}"#).unwrap();

        backup_schema_file(
            &root,
            "schemas/items.schema.json",
            schema_path.as_path(),
        )
        .unwrap();

        let history = schema_history_dir(&root, "schemas/items.schema.json");
        let backups = std::fs::read_dir(history)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>();
        assert_eq!(backups.len(), 1);
        assert!(backups[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".json"));
        assert_eq!(
            std::fs::read_to_string(&backups[0]).unwrap(),
            r#"{"title":"Items"}"#
        );
    }

    #[test]
    fn backup_schema_file_ignores_non_schemas_and_missing_files() {
        let root = test_root();
        std::fs::create_dir_all(&root).unwrap();
        let live_path = root.join("cloud.config.json");
        std::fs::write(&root.join("placeholder"), "").unwrap();
        backup_schema_file(&root, "cloud.config.json", &live_path).unwrap();
        backup_schema_file(
            &root,
            "schemas/missing.schema.json",
            &root.join("schemas/missing.schema.json"),
        )
        .unwrap();

        assert!(!root.join(".cloud-shell/schema-history").exists());
    }

    #[test]
    fn pairing_server_url_uses_localhost_for_placeholder_domains() {
        let mut config = super::AppConfig {
            branding: api_basement::config::Branding {
                name: "Test".to_string(),
                primary_color: "#0ea5e9".to_string(),
                logo_path: "assets/logo.svg".into(),
            },
            custom_css_path: "styles/custom.css".into(),
            schema_paths: vec![],
            storage_dir: None,
            custom_endpoints: vec![],
            tunnel: Default::default(),
            cors_origins: vec![],
            app_packs: vec![],
            compatibility_routes: vec![],
        };

        for domain in ["cloud-shell.dev", "your-domain.com"] {
            config.tunnel.domain = Some(domain.to_string());
            assert_eq!(pairing_server_url(&config), "http://localhost:3000");
        }
    }

    #[test]
    fn provider_base_urls_default_to_openai() {
        assert_eq!(
            normalized_provider_base_url("openai", "http://ignored.example/v1"),
            "https://api.openai.com/v1"
        );
        assert_eq!(
            normalized_provider_base_url("unknown", "http://ignored.example"),
            "https://api.openai.com/v1"
        );
    }

    #[test]
    fn schema_path_updates_are_persisted_and_refreshed() {
        let root = test_root();
        std::fs::create_dir_all(&root).unwrap();
        let config_path = root.join("cloud.config.json");
        std::fs::write(
            &config_path,
            serde_json::to_string_pretty(&serde_json::json!({
                "branding":{"name":"Test","primary_color":"#0ea5e9","logo_path":"assets/logo.svg"},
                "custom_css_path":"styles/custom.css",
                "schema_paths":["schemas/existing.schema.json"],
                "custom_endpoints":[],
                "app_packs":[],
                "compatibility_routes":[],
                "cors_origins":[],
                "tunnel":{}
            }))
            .unwrap(),
        )
        .unwrap();
        let config = AppConfig::load(&config_path).unwrap();
        let state = SettingsState::new(root.clone(), &config, false);

        update_schema_paths(&state, |paths| {
            paths.push("schemas/new.schema.json".to_string());
        })
        .unwrap();
        assert_eq!(
            state.snapshot().schema_paths,
            vec![
                "schemas/existing.schema.json",
                "schemas/new.schema.json"
            ]
        );
        let persisted: Value =
            serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(persisted["schema_paths"].as_array().unwrap().len(), 2);

        let mut refreshed: Value = persisted;
        refreshed["schema_paths"] =
            serde_json::json!(["schemas/reloaded.schema.json"]);
        std::fs::write(
            &config_path,
            serde_json::to_string_pretty(&refreshed).unwrap(),
        )
        .unwrap();
        refresh_schema_paths_from_cloud_config(&state).unwrap();
        assert_eq!(
            state.snapshot().schema_paths,
            vec!["schemas/reloaded.schema.json"]
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ai_config_missing_and_invalid_files_are_distinct() {
        let root = test_root();
        assert_eq!(read_ai_config(&root).unwrap().provider, "openai");

        let path = ai_config_path(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "{invalid").unwrap();
        assert!(!read_ai_config(&root).unwrap_err().is_empty());
    }

    #[test]
    fn app_pack_installer_is_idempotent_and_preserves_config_values() {
        let root = test_root();
        prepare_test_app_pack(&root);
        std::fs::write(
            root.join("cloud.config.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "branding": {"name":"Custom","primary_color":"#abcdef","logo_path":"custom.svg"},
                "custom_css_path":"styles/custom.css",
                "schema_paths":["schemas/existing.schema.json"],
                "custom_endpoints":[],
                "app_packs":["existing"],
                "compatibility_routes":[{"alias":"existing","collection":"existing"}],
                "cors_origins":[],
                "tunnel":{"mode":"lan"},
                "unrelated":{"preserve":true}
            }))
            .unwrap(),
        )
        .unwrap();

        let created = install_app_pack(&root, "fixture").unwrap();
        let repeated = install_app_pack(&root, "fixture").unwrap();
        assert_eq!(created.len(), 2);
        assert!(repeated.is_empty());

        let config: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("cloud.config.json")).unwrap())
                .unwrap();
        assert_eq!(config["branding"]["name"], "Custom");
        assert_eq!(config["unrelated"]["preserve"], true);
        assert_eq!(config["app_packs"].as_array().unwrap().len(), 2);
        assert_eq!(config["schema_paths"].as_array().unwrap().len(), 3);
        assert_eq!(config["compatibility_routes"].as_array().unwrap().len(), 3);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dashboard_and_settings_snapshot_commands_use_managed_state() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let dashboard = dashboard_state(&root);
        let app = tauri::test::mock_builder()
            .manage(settings)
            .manage(dashboard)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let dashboard = dashboard_snapshot(app.state::<DashboardState>());
        assert_eq!(dashboard.brand_name, "Test App");
        assert_eq!(dashboard.custom_css, ":root { --accent: #0ea5e9; }\n");
        let settings = settings_snapshot(app.state::<SettingsState>());
        assert!(settings.onboarding_required);
        assert_eq!(settings.cloud_config_path, "cloud.config.json");
    }

    #[tokio::test]
    async fn explorer_commands_execute_crud_against_temporary_database() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let explorer = explorer_state(&root).await;
        let app = tauri::test::mock_builder()
            .manage(settings)
            .manage(explorer)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        data_explorer_create_record(
            app.state::<ExplorerState>(),
            "items".to_string(),
            [("name".to_string(), "Created".to_string())].into(),
        )
        .await
        .unwrap();
        let initial = data_explorer_snapshot(app.state::<ExplorerState>())
            .await
            .unwrap();
        let id = initial.tables[0].rows[0].values["id"].clone();

        data_explorer_update_record(
            app.state::<ExplorerState>(),
            "items".to_string(),
            id.clone(),
            [
                ("id".to_string(), id.clone()),
                ("name".to_string(), "Updated".to_string()),
            ]
            .into(),
        )
        .await
        .unwrap();
        let updated = data_explorer_snapshot(app.state::<ExplorerState>())
            .await
            .unwrap();
        assert_eq!(updated.tables[0].rows[0].values["name"], "Updated");

        data_explorer_delete_record(
            app.state::<ExplorerState>(),
            "items".to_string(),
            id,
        )
        .await
        .unwrap();
        assert!(data_explorer_snapshot(app.state::<ExplorerState>())
            .await
            .unwrap()
            .tables[0]
            .rows
            .is_empty());
    }

    #[tokio::test]
    async fn settings_commands_read_write_and_manage_schemas() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let app = tauri::test::mock_builder()
            .manage(settings)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<SettingsState>();

        settings_write_file(
            state.clone(),
            "notes.txt".to_string(),
            "hello".to_string(),
        )
        .await
        .unwrap();
        assert_eq!(
            settings_read_file(state.clone(), "notes.txt".to_string())
                .await
                .unwrap(),
            "hello"
        );

        let relative =
            settings_create_schema(state.clone(), "Team Tasks".to_string())
                .await
                .unwrap();
        assert_eq!(relative, "schemas/team_tasks.schema.json");
        assert!(state.snapshot().schema_paths.contains(&relative));
        assert_eq!(
            settings_create_schema(state.clone(), "Team Tasks".to_string())
                .await
                .unwrap_err(),
            "schema 'schemas/team_tasks.schema.json' already exists"
        );

        std::fs::write(
            root.join("schemas/team_tasks.schema.json"),
            r#"{"title":"Changed"}"#,
        )
        .unwrap();
        settings_delete_schema(state.clone(), relative.clone())
            .await
            .unwrap();
        let restored = settings_restore_schema_version(state.clone(), relative.clone())
            .await
            .unwrap();
        assert!(restored.contains("restored"));
        assert!(root.join(&relative).exists());
        let config: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("cloud.config.json")).unwrap())
                .unwrap();
        assert!(config["schema_paths"]
            .as_array()
            .unwrap()
            .iter()
            .all(|path| path.as_str() != Some(relative.as_str())));
    }

    #[tokio::test]
    async fn app_pack_and_onboarding_commands_update_workspace() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        prepare_test_app_pack(&root);
        let app = tauri::test::mock_builder()
            .manage(settings)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<SettingsState>();

        let packs = settings_list_app_packs(state.clone()).await.unwrap();
        assert_eq!(packs[0].id, "fixture");
        let created = settings_install_app_pack(state.clone(), "fixture".to_string())
            .await
            .unwrap();
        assert_eq!(created.len(), 2);

        settings_complete_onboarding(
            state.clone(),
            "  Onboarded  ".to_string(),
            "#123456".to_string(),
            ".data".to_string(),
            vec!["fixture".to_string()],
        )
        .await
        .unwrap();
        assert!(!state.snapshot().onboarding_required);
        assert!(root.join(".data").is_dir());
        assert!(root.join(".cloud-shell/onboarding.json").is_file());
        let config: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("cloud.config.json")).unwrap())
                .unwrap();
        assert_eq!(config["branding"]["name"], "Onboarded");
        assert_eq!(config["storage_dir"], ".data");
    }

    #[tokio::test]
    async fn workspace_snapshot_commands_round_trip_changes() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let app = tauri::test::mock_builder()
            .manage(settings)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<SettingsState>();

        let snapshot_path = settings_export_workspace_snapshot(state.clone())
            .await
            .unwrap();
        assert!(snapshot_path.starts_with(".cloud-shell/backups/"));
        std::fs::write(
            root.join("styles/custom.css"),
            ":root { --accent: #ffffff; }",
        )
        .unwrap();
        settings_restore_workspace_snapshot(state, snapshot_path)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("styles/custom.css")).unwrap(),
            ":root { --accent: #0ea5e9; }\n"
        );
    }

    #[tokio::test]
    async fn pairing_commands_issue_list_revoke_and_rotate_tokens() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let app = tauri::test::mock_builder()
            .manage(settings)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<SettingsState>();

        let pairing = auth_pairing_snapshot(state.clone()).await.unwrap();
        assert!(pairing.setup_token.starts_with("cloud-shell://pair?token="));
        assert!(pairing.qr_svg.contains("<svg"));
        assert!(pairing.app_tokens.is_empty());

        let issued =
            auth_issue_app_token(state.clone(), "  Test Phone  ".to_string())
                .await
                .unwrap();
        assert_eq!(issued.app_tokens.len(), 1);
        let token_id = issued.app_tokens[0].id.clone();
        let revoked = auth_revoke_app_token(state.clone(), token_id)
            .await
            .unwrap();
        assert!(revoked.app_tokens[0].revoked);
        assert_eq!(
            auth_issue_app_token(state.clone(), "   ".to_string())
                .await
                .unwrap_err(),
            "App name cannot be empty"
        );

        let reissued = auth_reissue_pairing_token(state).await.unwrap();
        assert!(reissued
            .status
            .contains("old tokens are invalidated"));
    }

    #[tokio::test]
    async fn tunnel_commands_snapshot_and_apply_preset() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let dashboard = dashboard_state(&root);
        let runtime = TunnelRuntimeState::new("127.0.0.1:3015".parse().unwrap());
        let app = tauri::test::mock_builder()
            .manage(settings)
            .manage(dashboard)
            .manage(runtime)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let initial = tunnel_preset_snapshot(
            app.state::<SettingsState>(),
            app.state::<DashboardState>(),
        )
        .await
        .unwrap();
        assert_eq!(initial.mode, "lan");
        assert_eq!(initial.status, "starting");

        let applied = tunnel_apply_preset(
            app.state::<SettingsState>(),
            app.state::<DashboardState>(),
            app.state::<TunnelRuntimeState>(),
            " tailscale ".to_string(),
            Some(" device.tailnet.ts.net ".to_string()),
            Some("ignored".to_string()),
        )
        .await
        .unwrap();
        assert_eq!(applied.mode, "tailscale");
        assert_eq!(
            applied.tailscale_hostname.as_deref(),
            Some("device.tailnet.ts.net")
        );
        assert!(applied.cloudflared_token_configured);
        let config: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("cloud.config.json")).unwrap())
                .unwrap();
        assert_eq!(config["tunnel"]["mode"], "tailscale");

        assert_eq!(
            tunnel_apply_preset(
                app.state::<SettingsState>(),
                app.state::<DashboardState>(),
                app.state::<TunnelRuntimeState>(),
                "unknown".to_string(),
                None,
                None,
            )
            .await
            .unwrap_err(),
            "Unknown tunnel preset"
        );
    }

    #[tokio::test]
    async fn ai_commands_snapshot_save_preflight_and_apply_schema() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let explorer = explorer_state(&root).await;
        let app = tauri::test::mock_builder()
            .manage(settings)
            .manage(explorer)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<SettingsState>();

        let initial = ai_snapshot(state.clone()).await.unwrap();
        assert_eq!(initial.provider, "openai");
        assert_eq!(initial.status, "API key is required to discover models.");
        let saved = ai_save_config(
            state.clone(),
            "openai-compatible".to_string(),
            "http://127.0.0.1:9/v1/".to_string(),
            "".to_string(),
            "local-model".to_string(),
        )
        .await
        .unwrap();
        assert_eq!(saved.base_url, "http://127.0.0.1:9/v1");
        assert!(!saved.api_key_configured);

        assert_eq!(
            ai_chat(
                state.clone(),
                vec![AiChatMessage {
                    role: "user".to_string(),
                    content: "Hello".to_string(),
                }],
            )
            .await
            .unwrap_err(),
            "Add an API key for the selected provider."
        );

        let relative = ai_apply_suggested_schema(
            state,
            app.state::<ExplorerState>(),
            "Generated Notes".to_string(),
            serde_json::to_string(&serde_json::json!({
                "title":"Generated Notes",
                "type":"object",
                "properties":{"id":{"type":"string"},"name":{"type":"string"}},
                "required":["name"],
                "additionalProperties":true
            }))
            .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(relative, "schemas/generated_notes.schema.json");
        assert!(app
            .state::<ExplorerState>()
            .snapshot()
            .await
            .tables
            .iter()
            .any(|table| table.schema_name == "generated_notes"));
    }

    #[tokio::test]
    async fn storage_picker_adapter_returns_selected_path_or_none() {
        let selected = PathBuf::from("/tmp/selected-storage");
        assert_eq!(
            pick_storage_directory_with(move || Some(selected))
                .await
                .unwrap()
                .unwrap(),
            "/tmp/selected-storage"
        );
        assert!(pick_storage_directory_with(|| None)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn ai_model_discovery_supports_all_local_mocked_providers() {
        let (ollama_url, ollama_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"models":[{"name":"llama3"},{"name":7}]}),
        )
        .await;
        let ollama = fetch_ai_models(&AiConfig {
            provider: "ollama".to_string(),
            api_key: String::new(),
            base_url: format!("{ollama_url}/"),
            model: String::new(),
        })
        .await
        .unwrap();
        assert_eq!(ollama, vec!["llama3"]);
        assert!(ollama_request.await.unwrap().starts_with("GET /api/tags "));

        let (openai_url, openai_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"data":[{"id":"gpt-local"},{"id":9}]}),
        )
        .await;
        let openai = fetch_ai_models(&AiConfig {
            provider: "openai-compatible".to_string(),
            api_key: "test-key".to_string(),
            base_url: format!("{openai_url}/v1/"),
            model: String::new(),
        })
        .await
        .unwrap();
        assert_eq!(openai, vec!["gpt-local"]);
        let openai_request = openai_request.await.unwrap();
        assert!(openai_request.starts_with("GET /v1/models "));
        assert!(openai_request.contains("authorization: Bearer test-key"));

        let (anthropic_url, anthropic_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"data":[{"id":"claude-local"}]}),
        )
        .await;
        let anthropic = fetch_ai_models(&AiConfig {
            provider: "anthropic".to_string(),
            api_key: "anthropic-key".to_string(),
            base_url: anthropic_url,
            model: String::new(),
        })
        .await
        .unwrap();
        assert_eq!(anthropic, vec!["claude-local"]);
        let anthropic_request = anthropic_request.await.unwrap();
        assert!(anthropic_request.starts_with("GET /v1/models "));
        assert!(anthropic_request.contains("x-api-key: anthropic-key"));
        assert!(anthropic_request.contains("anthropic-version: 2023-06-01"));

        assert!(fetch_ai_models(&AiConfig {
            provider: "openai".to_string(),
            api_key: String::new(),
            base_url: openai_url,
            model: String::new(),
        })
        .await
        .unwrap()
        .is_empty());
        assert!(fetch_ai_models(&AiConfig {
            provider: "unknown".to_string(),
            api_key: String::new(),
            base_url: String::new(),
            model: String::new(),
        })
        .await
        .unwrap()
        .is_empty());
    }

    #[tokio::test]
    async fn ai_chat_builds_openai_anthropic_and_ollama_requests() {
        let messages = vec![
            AiChatMessage {
                role: "system".to_string(),
                content: "ignored".to_string(),
            },
            AiChatMessage {
                role: "user".to_string(),
                content: "Hello".to_string(),
            },
            AiChatMessage {
                role: "assistant".to_string(),
                content: "Hi".to_string(),
            },
        ];

        let (openai_url, openai_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"choices":[{"message":{"content":"openai reply"}}]}),
        )
        .await;
        let openai = ai_chat_openai(
            &AiConfig {
                provider: "openai-compatible".to_string(),
                api_key: "openai-key".to_string(),
                base_url: format!("{openai_url}/v1"),
                model: "local-model".to_string(),
            },
            "system context",
            &messages,
        )
        .await
        .unwrap();
        assert_eq!(openai, "openai reply");
        let openai_request = openai_request.await.unwrap();
        assert!(openai_request.starts_with("POST /v1/chat/completions "));
        assert!(openai_request.contains(r#""role":"system"#));
        assert!(openai_request.contains(r#""content":"system context"#));
        assert!(!openai_request.contains("ignored"));
        assert!(openai_request.contains(r#""temperature":0.2"#));

        let (anthropic_url, anthropic_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"content":[{"text":"anthropic reply"}]}),
        )
        .await;
        let anthropic = ai_chat_anthropic(
            &AiConfig {
                provider: "anthropic".to_string(),
                api_key: "anthropic-key".to_string(),
                base_url: anthropic_url,
                model: "claude-test".to_string(),
            },
            "anthropic system",
            &messages,
        )
        .await
        .unwrap();
        assert_eq!(anthropic, "anthropic reply");
        let anthropic_request = anthropic_request.await.unwrap();
        assert!(anthropic_request.starts_with("POST /v1/messages "));
        assert!(anthropic_request.contains(r#""max_tokens":4096"#));
        assert!(anthropic_request.contains(r#""system":"anthropic system"#));

        let (ollama_url, ollama_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"message":{"content":"ollama reply"}}),
        )
        .await;
        let ollama = ai_chat_ollama(
            &AiConfig {
                provider: "ollama".to_string(),
                api_key: String::new(),
                base_url: format!("{ollama_url}/"),
                model: "llama3".to_string(),
            },
            "ollama system",
            &messages,
        )
        .await
        .unwrap();
        assert_eq!(ollama, "ollama reply");
        let ollama_request = ollama_request.await.unwrap();
        assert!(ollama_request.starts_with("POST /api/chat "));
        assert!(ollama_request.contains(r#""stream":false"#));
        assert!(ollama_request.contains(r#""role":"system"#));
        assert!(ollama_request.contains(r#""content":"ollama system"#));
    }

    #[tokio::test]
    async fn ai_chat_fetches_documentation_and_handles_provider_errors() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        std::fs::write(root.join("README.md"), "Local README context").unwrap();
        let (documentation_url, documentation_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"guide":"Use the documented fields"}),
        )
        .await;
        let (provider_url, provider_request) = mock_http_server(
            "200 OK",
            serde_json::json!({"message":{"content":"documented reply"}}),
        )
        .await;
        write_ai_config(
            &root,
            &AiConfig {
                provider: "ollama".to_string(),
                api_key: String::new(),
                base_url: provider_url,
                model: "llama3".to_string(),
            },
        )
        .unwrap();
        let app = tauri::test::mock_builder()
            .manage(settings)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let reply = ai_chat(
            app.state::<SettingsState>(),
            vec![AiChatMessage {
                role: "user".to_string(),
                content: format!("Follow <{documentation_url}/guide>, please"),
            }],
        )
        .await
        .unwrap();
        assert_eq!(reply.reply, "documented reply");
        assert!(documentation_request
            .await
            .unwrap()
            .starts_with("GET /guide "));
        let provider_request = provider_request.await.unwrap();
        assert!(provider_request.contains("Local README context"));
        assert!(provider_request.contains("DOCUMENTATION FROM"));
        assert!(provider_request.contains("Use the documented fields"));

        let (error_url, _) = mock_http_server("500 Internal Server Error", serde_json::json!({})).await;
        let error = ai_chat_ollama(
            &AiConfig {
                provider: "ollama".to_string(),
                api_key: String::new(),
                base_url: error_url.clone(),
                model: "llama3".to_string(),
            },
            "system",
            &[],
        )
        .await
        .unwrap_err();
        assert!(error.contains("500 Internal Server Error"));

        let (empty_url, _) =
            mock_http_server("200 OK", serde_json::json!({"unexpected":true})).await;
        assert_eq!(
            ai_chat_ollama(
                &AiConfig {
                    provider: "ollama".to_string(),
                    api_key: String::new(),
                    base_url: empty_url,
                    model: "llama3".to_string(),
                },
                "system",
                &[],
            )
            .await
            .unwrap(),
            "No response was returned."
        );
    }

    #[tokio::test]
    async fn ai_chat_validates_missing_model_and_provider_and_schema_payloads() {
        let root = test_root();
        let settings = prepare_workspace(&root);
        let explorer = explorer_state(&root).await;
        let app = tauri::test::mock_builder()
            .manage(settings)
            .manage(explorer)
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let state = app.state::<SettingsState>();

        write_ai_config(
            &root,
            &AiConfig {
                provider: "ollama".to_string(),
                api_key: String::new(),
                base_url: "http://127.0.0.1:9".to_string(),
                model: String::new(),
            },
        )
        .unwrap();
        assert_eq!(
            ai_chat(state.clone(), Vec::new()).await.unwrap_err(),
            "Select an AI model first."
        );
        write_ai_config(
            &root,
            &AiConfig {
                provider: "unsupported".to_string(),
                api_key: "key".to_string(),
                base_url: "http://127.0.0.1:9".to_string(),
                model: "model".to_string(),
            },
        )
        .unwrap();
        assert_eq!(
            ai_chat(state.clone(), Vec::new()).await.unwrap_err(),
            "Unknown AI provider."
        );

        assert_eq!(
            ai_apply_suggested_schema(
                state.clone(),
                app.state::<ExplorerState>(),
                " ".to_string(),
                "{}".to_string(),
            )
            .await
            .unwrap_err(),
            "Schema name cannot be empty"
        );
        assert!(ai_apply_suggested_schema(
            state.clone(),
            app.state::<ExplorerState>(),
            "invalid".to_string(),
            "{not json".to_string(),
        )
        .await
        .is_err());
        assert_eq!(
            ai_apply_suggested_schema(
                state.clone(),
                app.state::<ExplorerState>(),
                "wrong type".to_string(),
                r#"{"type":"array","properties":{}}"#.to_string(),
            )
            .await
            .unwrap_err(),
            "Suggested schema must be a JSON object schema."
        );
        assert_eq!(
            ai_apply_suggested_schema(
                state,
                app.state::<ExplorerState>(),
                "missing properties".to_string(),
                r#"{"type":"object"}"#.to_string(),
            )
            .await
            .unwrap_err(),
            "Suggested schema must define a properties object."
        );
    }
}

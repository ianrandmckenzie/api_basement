use std::collections::HashMap;
use std::path::{Path, PathBuf};

use clap::Parser;
use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use api_basement::app_packs;
use api_basement::auth::{self, AuthManager};
use api_basement::cli::{
    AiActions, AppPackActions, Command, RecordActions, SchemaActions, TokenActions, TunnelActions,
    WorkspaceActions,
};
use api_basement::config::AppConfig;
use api_basement::server;
use api_basement::storage::StorageEngine;
use api_basement::validation::validate_config;
use api_basement::workspace;

#[tokio::main]
async fn main() {
    let command = Command::parse();

    let result = match command.action {
        api_basement::cli::Actions::Validate { config } => validate_action(&config),
        api_basement::cli::Actions::Serve { config, bind } => serve_action(&config, bind).await,
        api_basement::cli::Actions::Pair { config } => pair_action(&config),
        api_basement::cli::Actions::Record { action } => run_record_command(action).await,
        api_basement::cli::Actions::Schema { action } => run_schema_command(action),
        api_basement::cli::Actions::AppPack { action } => run_app_pack_command(action),
        api_basement::cli::Actions::Tunnel { action } => run_tunnel_command(action),
        api_basement::cli::Actions::Ai { action } => run_ai_command(action).await,
        api_basement::cli::Actions::Workspace { action } => run_workspace_command(action),
        api_basement::cli::Actions::Token { action } => run_token_command(action),
    };

    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn validate_action(config: &Path) -> Result<(), String> {
    let loaded = AppConfig::load(config).map_err(|error| error.to_string())?;
    validate_config(&loaded, config.parent()).map_err(|error| error.to_string())
}

async fn serve_action(config: &Path, bind: std::net::SocketAddr) -> Result<(), String> {
    let loaded = AppConfig::load(config).map_err(|error| error.to_string())?;
    server::run(loaded, config.parent(), bind)
        .await
        .map_err(|error| error.to_string())
}

fn pair_action(config: &Path) -> Result<(), String> {
    let loaded = AppConfig::load(config).map_err(|error| error.to_string())?;
    let token = auth::setup_token_for_config(&loaded, config.parent())
        .map_err(|error| error.to_string())?;
    println!("{token}");
    Ok(())
}

async fn open_storage_engine(
    config: &AppConfig,
    config_path: &Path,
) -> Result<StorageEngine, String> {
    let config_dir = config_path.parent().unwrap_or_else(|| Path::new("."));
    let db_path = config_dir.join(".cloud-shell/state.db");
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&db_path)
                .create_if_missing(true),
        )
        .await
        .map_err(|error| error.to_string())?;

    let mut schemas = HashMap::new();
    for schema_path in &config.schema_paths {
        let resolved = if schema_path.is_relative() {
            config_dir.join(schema_path)
        } else {
            schema_path.clone()
        };
        let contents = std::fs::read_to_string(&resolved).map_err(|error| error.to_string())?;
        let mut schema_json: Value =
            serde_json::from_str(&contents).map_err(|error| error.to_string())?;
        if let Value::Object(map) = &mut schema_json {
            map.entry("x-file-upload".to_string())
                .or_insert(Value::Bool(true));
        }
        let stem = resolved
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("objects");
        let collection = stem.strip_suffix(".schema").unwrap_or(stem).to_string();
        schemas.insert(
            collection,
            StorageEngine::collection_schema_from_value(schema_json)
                .map_err(|error| error.to_string())?,
        );
    }

    StorageEngine::new(pool, schemas, config_dir.join(".cloud-shell/storage"))
        .await
        .map_err(|error| error.to_string())
}

async fn run_record_command(action: RecordActions) -> Result<(), String> {
    match action {
        RecordActions::List { collection, config } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let engine = open_storage_engine(&loaded, &config).await?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &engine
                        .list_records(&collection)
                        .await
                        .map_err(|error| error.to_string())?
                )
                .map_err(|error| error.to_string())?
            );
        }
        RecordActions::Get {
            collection,
            id,
            config,
        } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let engine = open_storage_engine(&loaded, &config).await?;
            match engine
                .get_record(&collection, &id)
                .await
                .map_err(|error| error.to_string())?
            {
                Some(record) => println!(
                    "{}",
                    serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?
                ),
                None => return Err("record not found".to_string()),
            }
        }
        RecordActions::Create {
            collection,
            json,
            config,
        } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let engine = open_storage_engine(&loaded, &config).await?;
            let value: Value = serde_json::from_str(&json).map_err(|error| error.to_string())?;
            let record = engine
                .create_json_record(&collection, value)
                .await
                .map_err(|error| error.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?
            );
        }
        RecordActions::Update {
            collection,
            id,
            json,
            config,
        } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let engine = open_storage_engine(&loaded, &config).await?;
            let value: Value = serde_json::from_str(&json).map_err(|error| error.to_string())?;
            match engine
                .update_json_record(&collection, &id, value)
                .await
                .map_err(|error| error.to_string())?
            {
                Some(record) => println!(
                    "{}",
                    serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?
                ),
                None => return Err("record not found".to_string()),
            }
        }
        RecordActions::Delete {
            collection,
            id,
            config,
        } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let engine = open_storage_engine(&loaded, &config).await?;
            if engine
                .delete_json_record(&collection, &id)
                .await
                .map_err(|error| error.to_string())?
            {
                println!("Deleted {collection}/{id}");
            } else {
                return Err("record not found".to_string());
            }
        }
    }
    Ok(())
}

fn run_schema_command(action: SchemaActions) -> Result<(), String> {
    match action {
        SchemaActions::List { config } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            for path in loaded.schema_paths {
                println!("{}", path.to_string_lossy());
            }
        }
        SchemaActions::Create { name, json, config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let file_name = schema_file_name(&name)?;
            let relative_path = format!("schemas/{file_name}");
            let absolute_path = root.join(&relative_path);
            std::fs::create_dir_all(root.join("schemas")).map_err(|error| error.to_string())?;

            let schema = match json {
                Some(json) => {
                    let value: Value =
                        serde_json::from_str(&json).map_err(|error| error.to_string())?;
                    if value.get("type").and_then(Value::as_str) != Some("object") {
                        return Err("Schema must be a JSON object".to_string());
                    }
                    value
                }
                None => json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "title": schema_title(&name),
                    "type": "object",
                    "properties": {
                        "id": {"type":"string"},
                        "name": {"type":"string"}
                    },
                    "required": ["id", "name"],
                    "additionalProperties": true
                }),
            };
            std::fs::write(
                &absolute_path,
                serde_json::to_string_pretty(&schema).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            update_config_schema_paths(&config, Some(&relative_path))?;
            println!("{relative_path}");
        }
        SchemaActions::Delete { schema, config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let relative_path = if Path::new(&schema).is_absolute() {
                Path::new(&schema)
                    .strip_prefix(root)
                    .unwrap_or(Path::new(&schema))
                    .to_string_lossy()
                    .to_string()
            } else {
                schema
            };
            let absolute_path = root.join(&relative_path);
            if absolute_path.exists() {
                std::fs::remove_file(&absolute_path).map_err(|error| error.to_string())?;
            }
            update_config_schema_paths(&config, None).map_err(|error| error.to_string())?;
            // Re-read and remove the exact path.
            let mut value: Value = serde_json::from_str(
                &std::fs::read_to_string(&config).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            if let Value::Object(map) = &mut value {
                if let Some(paths) = map.get_mut("schema_paths").and_then(Value::as_array_mut) {
                    paths.retain(|path| path.as_str() != Some(relative_path.as_str()));
                }
            }
            std::fs::write(
                &config,
                serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            println!("Deleted {relative_path}");
        }
    }
    Ok(())
}

fn schema_file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Schema name cannot be empty".to_string());
    }
    let normalized = name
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

fn schema_title(name: &str) -> String {
    name.split(|character: char| character == '_' || character == '-' || character.is_whitespace())
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            let mut chars = segment.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn update_config_schema_paths(config_path: &Path, add: Option<&str>) -> Result<(), String> {
    let mut value: Value = serde_json::from_str(
        &std::fs::read_to_string(config_path).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if let Value::Object(map) = &mut value {
        let mut paths = map
            .get("schema_paths")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let Some(path) = add {
            if !paths.iter().any(|existing| existing == path) {
                paths.push(path.to_string());
            }
        }
        map.insert(
            "schema_paths".to_string(),
            Value::Array(paths.into_iter().map(Value::String).collect()),
        );
    }
    std::fs::write(
        config_path,
        serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn run_app_pack_command(action: AppPackActions) -> Result<(), String> {
    match action {
        AppPackActions::List => {
            let root = std::env::current_dir().map_err(|error| error.to_string())?;
            let folder = root.join("app_packs");
            let packs = app_packs::list_app_packs(&folder).map_err(|error| error.to_string())?;
            for pack in packs {
                println!("{} - {}", pack.id, pack.name);
            }
        }
        AppPackActions::Install { pack, config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let folder = root.join("app_packs");
            let pack = app_packs::app_pack(&folder, &pack)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "Unknown App Pack".to_string())?;
            std::fs::create_dir_all(root.join("schemas")).map_err(|error| error.to_string())?;

            let mut value: Value = serde_json::from_str(
                &std::fs::read_to_string(&config).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            let mut paths = value
                .get("schema_paths")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();

            for collection in pack.collections {
                let relative = format!("schemas/{}.schema.json", collection.name);
                let absolute = root.join(&relative);
                if !absolute.exists() {
                    std::fs::write(
                        &absolute,
                        serde_json::to_string_pretty(&collection.schema)
                            .map_err(|error| error.to_string())?,
                    )
                    .map_err(|error| error.to_string())?;
                }
                if !paths.iter().any(|path| path == &relative) {
                    paths.push(relative);
                }
            }

            if let Value::Object(map) = &mut value {
                map.insert(
                    "schema_paths".to_string(),
                    Value::Array(paths.into_iter().map(Value::String).collect()),
                );
                let mut packs = map
                    .get("app_packs")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if !packs.iter().any(|id| id == &pack.id) {
                    packs.push(pack.id.clone());
                }
                map.insert(
                    "app_packs".to_string(),
                    Value::Array(packs.into_iter().map(Value::String).collect()),
                );
            }
            std::fs::write(
                &config,
                serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            println!("Installed App Pack {}", pack.id);
        }
    }
    Ok(())
}

fn run_tunnel_command(action: TunnelActions) -> Result<(), String> {
    match action {
        TunnelActions::Status { config } => {
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            println!(
                "mode={} domain={} subdomain={} tailscale={}",
                loaded.tunnel.mode.as_deref().unwrap_or("lan"),
                loaded.tunnel_domain(),
                loaded.tunnel_subdomain(),
                loaded.tunnel.tailscale_hostname.as_deref().unwrap_or("-")
            );
        }
        TunnelActions::Set {
            preset,
            hostname,
            token,
            config,
        } => {
            let mode = preset.to_ascii_lowercase();
            if !matches!(mode.as_str(), "lan" | "tailscale" | "cloudflared") {
                return Err("Preset must be lan, tailscale, or cloudflared".to_string());
            }
            let mut value: Value = serde_json::from_str(
                &std::fs::read_to_string(&config).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            if let Value::Object(map) = &mut value {
                let mut tunnel = map
                    .get("tunnel")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                tunnel.insert("mode".to_string(), Value::String(mode.clone()));
                if let Some(hostname) = hostname.filter(|value| !value.trim().is_empty()) {
                    tunnel.insert("tailscale_hostname".to_string(), Value::String(hostname));
                }
                if let Some(token) = token.filter(|value| !value.trim().is_empty()) {
                    tunnel.insert("cloudflared_token".to_string(), Value::String(token));
                }
                if mode == "cloudflared" {
                    tunnel.insert(
                        "command".to_string(),
                        Value::String("cloudflared".to_string()),
                    );
                    tunnel.insert("args".to_string(), Value::Array(Vec::new()));
                }
                map.insert("tunnel".to_string(), Value::Object(tunnel));
            }
            std::fs::write(
                &config,
                serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            println!("Tunnel preset set to {mode}");
        }
    }
    Ok(())
}

fn run_workspace_command(action: WorkspaceActions) -> Result<(), String> {
    match action {
        WorkspaceActions::Export { config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let path =
                workspace::export_workspace_snapshot(root).map_err(|error| error.to_string())?;
            println!("{}", path.to_string_lossy());
        }
        WorkspaceActions::Restore { snapshot, config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let path = if Path::new(&snapshot).is_absolute() {
                PathBuf::from(snapshot)
            } else {
                root.join(snapshot)
            };
            workspace::restore_workspace_snapshot(root, &path)
                .map_err(|error| error.to_string())?;
            println!("Workspace restored");
        }
    }
    Ok(())
}

async fn run_ai_command(action: AiActions) -> Result<(), String> {
    match action {
        AiActions::Status { config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let path = root.join(".cloud-shell/ai.json");
            if !path.exists() {
                println!("AI provider: not configured");
                return Ok(());
            }
            let value: Value = serde_json::from_str(
                &std::fs::read_to_string(&path).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?
            );
        }
        AiActions::Complete {
            prompt,
            model,
            config,
        } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let path = root.join(".cloud-shell/ai.json");
            if !path.exists() {
                return Err("AI provider is not configured".to_string());
            }
            let mut value: Value = serde_json::from_str(
                &std::fs::read_to_string(&path).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            if let Some(model) = model {
                if let Value::Object(map) = &mut value {
                    map.insert("model".to_string(), Value::String(model));
                }
            }
            let provider = value
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("openai");
            let api_key = value.get("api_key").and_then(Value::as_str).unwrap_or("");
            let base_url = value.get("base_url").and_then(Value::as_str).unwrap_or("");
            let model = value.get("model").and_then(Value::as_str).unwrap_or("");
            if model.trim().is_empty() {
                return Err("AI model is not configured".to_string());
            }

            let client = reqwest::Client::new();
            let reply = match provider {
                "ollama" => {
                    let url = format!(
                        "{}/api/chat",
                        if base_url.trim().is_empty() {
                            "http://127.0.0.1:11434"
                        } else {
                            base_url.trim_end_matches('/')
                        }
                    );
                    let response = client
                        .post(url)
                        .json(&json!({
                            "model": model,
                            "messages": [{"role":"user","content":prompt}],
                            "stream": false
                        }))
                        .send()
                        .await
                        .map_err(|error| error.to_string())?;
                    if !response.status().is_success() {
                        return Err(format!("AI provider returned {}.", response.status()));
                    }
                    let value: Value = response.json().await.map_err(|error| error.to_string())?;
                    value
                        .pointer("/message/content")
                        .and_then(Value::as_str)
                        .unwrap_or("No response was returned.")
                        .to_string()
                }
                "anthropic" => {
                    let response = client
                        .post("https://api.anthropic.com/v1/messages")
                        .header("x-api-key", api_key)
                        .header("anthropic-version", "2023-06-01")
                        .json(&json!({
                            "model": model,
                            "max_tokens": 4096,
                            "messages": [{"role":"user","content":prompt}]
                        }))
                        .send()
                        .await
                        .map_err(|error| error.to_string())?;
                    if !response.status().is_success() {
                        return Err(format!("AI provider returned {}.", response.status()));
                    }
                    let value: Value = response.json().await.map_err(|error| error.to_string())?;
                    value
                        .get("content")
                        .and_then(Value::as_array)
                        .and_then(|parts| {
                            parts
                                .iter()
                                .filter_map(|part| part.get("text").and_then(Value::as_str))
                                .next()
                        })
                        .unwrap_or("No response was returned.")
                        .to_string()
                }
                "openai" | "openai-compatible" => {
                    let base = if base_url.trim().is_empty() {
                        "https://api.openai.com/v1"
                    } else {
                        base_url.trim_end_matches('/')
                    };
                    let response = client
                        .post(format!("{base}/chat/completions"))
                        .bearer_auth(api_key)
                        .json(&json!({
                            "model": model,
                            "messages": [{"role":"user","content":prompt}],
                            "temperature": 0.2
                        }))
                        .send()
                        .await
                        .map_err(|error| error.to_string())?;
                    if !response.status().is_success() {
                        return Err(format!("AI provider returned {}.", response.status()));
                    }
                    let value: Value = response.json().await.map_err(|error| error.to_string())?;
                    value
                        .pointer("/choices/0/message/content")
                        .and_then(Value::as_str)
                        .unwrap_or("No response was returned.")
                        .to_string()
                }
                _ => return Err("Unsupported AI provider".to_string()),
            };
            println!("{reply}");
        }
    }
    Ok(())
}

fn run_token_command(action: TokenActions) -> Result<(), String> {
    match action {
        TokenActions::List { config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let manager =
                AuthManager::load_or_create(Some(root)).map_err(|error| error.to_string())?;
            let tokens = manager
                .list_app_tokens()
                .map_err(|error| error.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&tokens).map_err(|error| error.to_string())?
            );
            let _ = &loaded;
        }
        TokenActions::Issue { name, config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let loaded = AppConfig::load(&config).map_err(|error| error.to_string())?;
            let manager =
                AuthManager::load_or_create(Some(root)).map_err(|error| error.to_string())?;
            let (setup_token, record) = manager
                .issue_app_token(&name, &loaded)
                .map_err(|error| error.to_string())?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"id": record.id, "name": record.name, "token": setup_token})
                )
                .map_err(|error| error.to_string())?
            );
        }
        TokenActions::Revoke { id, config } => {
            let root = config.parent().unwrap_or_else(|| Path::new("."));
            let manager =
                AuthManager::load_or_create(Some(root)).map_err(|error| error.to_string())?;
            if manager
                .revoke_app_token(&id)
                .map_err(|error| error.to_string())?
            {
                println!("Revoked token {id}");
            } else {
                return Err("Token not found or already revoked".to_string());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use tempfile::tempdir;

    fn write_config(root: &Path) -> PathBuf {
        let config = root.join("cloud.config.json");
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::create_dir_all(root.join("styles")).unwrap();
        std::fs::create_dir_all(root.join("schemas")).unwrap();
        std::fs::write(root.join("assets/logo.svg"), "<svg></svg>").unwrap();
        std::fs::write(root.join("styles/custom.css"), "body {}").unwrap();
        std::fs::write(
            root.join("schemas/tasks.schema.json"),
            r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","title":"Tasks","type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"done":{"type":"boolean"}},"required":["title"],"additionalProperties":true}"#,
        )
        .unwrap();
        std::fs::write(
            &config,
            serde_json::to_string_pretty(&json!({
                "branding":{"name":"Test","primary_color":"#0ea5e9","logo_path":"assets/logo.svg"},
                "custom_css_path":"styles/custom.css",
                "schema_paths":["schemas/tasks.schema.json"],
                "custom_endpoints":[],
                "tunnel":{"mode":"lan","domain":"localhost","subdomain":"test"},
                "cors_origins":["*"],
                "app_packs":[],
                "compatibility_routes":[]
            }))
            .unwrap(),
        )
        .unwrap();
        config
    }

    #[test]
    fn cli_parses_all_top_level_groups() {
        for args in [
            vec![
                "api_basement",
                "record",
                "list",
                "--collection",
                "tasks",
                "--config",
                "cloud.config.json",
            ],
            vec![
                "api_basement",
                "schema",
                "list",
                "--config",
                "cloud.config.json",
            ],
            vec!["api_basement", "app-pack", "list"],
            vec![
                "api_basement",
                "tunnel",
                "status",
                "--config",
                "cloud.config.json",
            ],
            vec![
                "api_basement",
                "ai",
                "status",
                "--config",
                "cloud.config.json",
            ],
            vec![
                "api_basement",
                "workspace",
                "export",
                "--config",
                "cloud.config.json",
            ],
            vec![
                "api_basement",
                "token",
                "list",
                "--config",
                "cloud.config.json",
            ],
        ] {
            assert!(Command::try_parse_from(args).is_ok());
        }
    }

    #[test]
    fn schema_file_name_and_title_are_normalized() {
        assert_eq!(
            schema_file_name("My Tasks").unwrap(),
            "my_tasks.schema.json"
        );
        assert_eq!(schema_title("my_tasks"), "My Tasks");
        assert!(schema_file_name("../bad").is_ok());
    }

    #[test]
    fn app_pack_list_and_install_are_data_driven() {
        let tempdir = tempdir().unwrap();
        let root = tempdir.path();
        std::fs::create_dir_all(root.join("app_packs")).unwrap();
        std::fs::write(
            root.join("app_packs/fixture.json"),
            serde_json::to_string_pretty(&json!({
                "id":"fixture","name":"Fixture","description":"Test pack",
                "collections":[{"name":"notes","schema":{"title":"Notes","type":"object","properties":{"title":{"type":"string"}},"required":["title"],"additionalProperties":true}}],
                "compatibility_routes":[{"alias":"notes","collection":"notes"}]
            })).unwrap(),
        ).unwrap();
        let packs = app_packs::list_app_packs(&root.join("app_packs")).unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].id, "fixture");
    }

    #[test]
    fn tunnel_set_updates_config_preset() {
        let tempdir = tempdir().unwrap();
        let config = write_config(tempdir.path());
        run_tunnel_command(api_basement::cli::TunnelActions::Set {
            preset: "tailscale".to_string(),
            hostname: Some("device.tailnet.ts.net".to_string()),
            token: None,
            config,
        })
        .unwrap();
        let value: Value = serde_json::from_str(
            &std::fs::read_to_string(tempdir.path().join("cloud.config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(value["tunnel"]["mode"], "tailscale");
        assert_eq!(
            value["tunnel"]["tailscale_hostname"],
            "device.tailnet.ts.net"
        );
    }

    #[tokio::test]
    async fn ai_status_reads_local_config() {
        let tempdir = tempdir().unwrap();
        let root = tempdir.path();
        let config = write_config(root);
        std::fs::create_dir_all(root.join(".cloud-shell")).unwrap();
        std::fs::write(root.join(".cloud-shell/ai.json"), r#"{"provider":"ollama","api_key":"","base_url":"http://127.0.0.1:11434","model":"llama3.2"}"#).unwrap();
        run_ai_command(AiActions::Status { config }).await.unwrap();
    }

    #[test]
    fn named_token_issue_list_revoke_works() {
        let tempdir = tempdir().unwrap();
        let root = tempdir.path();
        let config = write_config(root);
        run_token_command(TokenActions::Issue {
            name: "CLI Phone".to_string(),
            config: config.clone(),
        })
        .unwrap();
        let manager = auth::AuthManager::load_or_create(Some(root)).unwrap();
        let tokens = manager.list_app_tokens().unwrap();
        assert_eq!(tokens.len(), 1);
        assert!(manager.revoke_app_token(&tokens[0].id).unwrap());
    }

    #[tokio::test]
    async fn record_crud_helpers_round_trip() {
        let tempdir = tempdir().unwrap();
        let root = tempdir.path();
        let config = write_config(root);
        run_record_command(RecordActions::Create {
            collection: "tasks".to_string(),
            json: r#"{"title":"CLI task","done":false}"#.to_string(),
            config: config.clone(),
        })
        .await
        .unwrap();
        let loaded = AppConfig::load(&config).unwrap();
        let engine = open_storage_engine(&loaded, &config).await.unwrap();
        let records = engine.list_records("tasks").await.unwrap();
        assert_eq!(records.len(), 1);
        let id = records[0]["id"].as_str().unwrap().to_string();
        run_record_command(RecordActions::Delete {
            collection: "tasks".to_string(),
            id,
            config,
        })
        .await
        .unwrap();
    }
}

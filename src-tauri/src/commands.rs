use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::explorer::{ExplorerCatalogSnapshot, ExplorerState};
use crate::state::{DashboardSnapshot, DashboardState, SettingsSnapshot, SettingsState};
use cloud_shell_cli::workspace;
use cloud_shell_cli::auth::AuthManager;
use cloud_shell_cli::config::AppConfig;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct PairingSnapshot {
    pub status: String,
    pub secret_path: String,
    pub setup_token: String,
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

    Ok(PairingSnapshot {
        status: "Pairing secret ready".to_string(),
        secret_path: auth_manager.secret_path().to_string_lossy().to_string(),
        setup_token: auth_manager.sign_setup_token(&config),
    })
}

#[tauri::command]
pub async fn auth_reissue_pairing_token(
    state: State<'_, SettingsState>,
) -> Result<PairingSnapshot, String> {
    let (config, mut auth_manager) = load_app_config_and_auth(state.project_root())?;
    auth_manager.rotate_secret().map_err(|error| error.to_string())?;

    Ok(PairingSnapshot {
        status: "Pairing secret rotated; old tokens are invalidated".to_string(),
        secret_path: auth_manager.secret_path().to_string_lossy().to_string(),
        setup_token: auth_manager.sign_setup_token(&config),
    })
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

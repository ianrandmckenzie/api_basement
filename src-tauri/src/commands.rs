use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::explorer::{ExplorerCatalogSnapshot, ExplorerState};
use crate::state::{DashboardSnapshot, DashboardState, SettingsSnapshot, SettingsState};
use api_basement::workspace;
use api_basement::app_packs;
use api_basement::auth::AuthManager;
use api_basement::auth::AppToken;
use api_basement::config::AppConfig;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct PairingSnapshot {
    pub status: String,
    pub secret_path: String,
    pub setup_token: String,
    pub qr_svg: String,
    pub server_url: String,
    pub app_tokens: Vec<AppToken>,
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
    tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choose storage directory")
            .pick_folder()
            .map(|path| path.to_string_lossy().to_string())
    })
    .await
    .map_err(|error| error.to_string())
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

    fn test_root() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("api-basement-app-pack-{unique}"))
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
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use api_basement::config::AppConfig;
use api_basement::server;
use api_basement::tunnel::{self, TunnelConfig};
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};
use tokio::time::sleep;

mod commands;
mod explorer;
mod state;

use explorer::ExplorerState;
use state::{DashboardState, SettingsState};

const TRAY_ICON_RGBA: [u8; 16] = [
    14, 165, 233, 255,
    255, 255, 255, 255,
    255, 255, 255, 255,
    14, 165, 233, 255,
];

fn main() {
    let daemon_bind = reserve_local_port();
    let app_config_path = desktop_config_path();
    let onboarding_marker = app_config_path
        .parent()
        .map(|parent| parent.join(".cloud-shell/onboarding.json"))
        .unwrap_or_else(|| PathBuf::from(".cloud-shell/onboarding.json"));
    let onboarding_required = !app_config_path.exists() && !onboarding_marker.exists();
    let config = AppConfig::load(&app_config_path)
        .unwrap_or_else(|error| panic!("cloud.config.json should be usable for the desktop shell: {error}"));
    let config_dir = app_config_path
        .parent()
        .map(|path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
        .unwrap_or_else(|| Path::new(".").to_path_buf());
    let custom_css_path = config_dir.join(&config.custom_css_path);
    let custom_css = std::fs::read_to_string(&custom_css_path)
        .unwrap_or_else(|_| ":root { --accent: #0ea5e9; }\n".to_string());

    let dashboard_state = DashboardState::new(
        config.branding.name.clone(),
        config.branding.primary_color.clone(),
        custom_css_path,
        custom_css,
    );

    let settings_state = SettingsState::new(config_dir.clone(), &config, onboarding_required);

    let explorer_state = tauri::async_runtime::block_on(ExplorerState::initialize(
        config.clone(),
        config_dir.clone(),
    ))
    .expect("data explorer state should initialize");

    tauri::Builder::default()
        .manage(dashboard_state.clone())
        .manage(explorer_state.clone())
        .manage(settings_state.clone())
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .setup(move |app| {
            let tray_icon = Image::new(&TRAY_ICON_RGBA, 2, 2);
            let tray = TrayIconBuilder::new()
                .icon(tray_icon)
                .tooltip("api_basement")
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button, button_state, .. } = event {
                        if button == MouseButton::Left && button_state == MouseButtonState::Up {
                            if let Some(window) = tray.app_handle().get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    }
                })
                .build(app)?;

            let _tray = tray;

            let daemon_config = config.clone();
            let daemon_config_dir = config_dir.clone();
            let daemon_state = dashboard_state.clone();
            let daemon_storage = explorer_state.storage();
            daemon_state.update(|snapshot| {
                snapshot.daemon_status = "starting".to_string();
                snapshot.storage_status = "ready".to_string();
                snapshot.explorer_status = "ready".to_string();
            });
            tauri::async_runtime::spawn(async move {
                daemon_state.update(|snapshot| {
                    snapshot.daemon_status = "running".to_string();
                    snapshot.storage_status = "running".to_string();
                    snapshot.explorer_status = "ready".to_string();
                });

                if let Err(error) = server::run_with_storage_engine(
                    daemon_config,
                    Some(daemon_config_dir.as_path()),
                    daemon_bind,
                    daemon_storage,
                )
                .await
                {
                    eprintln!("daemon failed: {error}");
                    daemon_state.update(|snapshot| {
                        snapshot.daemon_status = "failed".to_string();
                        snapshot.storage_status = "failed".to_string();
                    });
                }
            });

            let tunnel_state = dashboard_state.clone();
            tauri::async_runtime::spawn(async move {
                let tunnel_handle = tunnel::spawn(
                    tunnel::TunnelBackendSelection::from_config(&config),
                    TunnelConfig::from_bind(
                        daemon_bind,
                        config.tunnel_domain(),
                        config.tunnel_subdomain(),
                    ),
                );
                let mut tunnel_updates = tunnel_handle.subscribe();

                loop {
                    if tunnel_updates.changed().await.is_err() {
                        tunnel_state.update(|snapshot| {
                            snapshot.tunnel_status = "disconnected".to_string();
                            snapshot.tunnel_details = "tunnel status stream closed".to_string();
                        });
                        break;
                    }

                    let status = tunnel_updates.borrow().clone();
                    tunnel_state.update(|snapshot| {
                        snapshot.tunnel_status = status.as_ref().map(|status| status.state.clone()).unwrap_or_else(|| "starting".to_string());
                        snapshot.tunnel_url = status.as_ref().and_then(|status| status.external_url.clone());
                        snapshot.tunnel_backend = status.as_ref().map(|status| status.backend_label.clone()).unwrap_or_else(|| "mock".to_string());
                        snapshot.tunnel_details = status.as_ref().map(|status| status.details.clone()).unwrap_or_else(|| "waiting for tunnel backend".to_string());
                    });

                    sleep(Duration::from_millis(100)).await;
                }
            });

            let refresh_state = dashboard_state.clone();
            tauri::async_runtime::spawn(async move {
                let mut system = sysinfo::System::new_all();
                let mut disks = sysinfo::Disks::new_with_refreshed_list();

                loop {
                    system.refresh_all();
                    disks.refresh(true);

                    let cpu_usage = if system.cpus().is_empty() {
                        0.0
                    } else {
                        system.cpus().iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / system.cpus().len() as f32
                    };

                    let memory_total = system.total_memory();
                    let memory_used = system.used_memory();
                    let (disk_total, disk_used) = primary_disk_usage(&disks)
                        .map(|disk| {
                            let total_space = disk.total_space();
                            let available_space = disk.available_space();
                            (total_space, total_space.saturating_sub(available_space))
                        })
                        .unwrap_or((0, 0));

                    refresh_state.update(|snapshot| {
                        snapshot.cpu_usage = cpu_usage;
                        snapshot.memory_total = memory_total;
                        snapshot.memory_used = memory_used;
                        snapshot.disk_total = disk_total;
                        snapshot.disk_used = disk_used;
                    });

                    sleep(Duration::from_secs(2)).await;
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::dashboard_snapshot,
            commands::data_explorer_snapshot,
            commands::data_explorer_create_record,
            commands::data_explorer_update_record,
            commands::data_explorer_delete_record,
            commands::settings_snapshot,
            commands::settings_read_file,
            commands::settings_write_file,
            commands::settings_create_schema,
            commands::settings_install_app_pack,
            commands::settings_list_app_packs,
            commands::settings_delete_schema,
            commands::settings_restore_schema_version,
            commands::settings_export_workspace_snapshot,
            commands::settings_restore_workspace_snapshot,
            commands::settings_complete_onboarding,
            commands::settings_pick_storage_directory,
            commands::auth_pairing_snapshot,
            commands::auth_reissue_pairing_token,
            commands::auth_issue_app_token,
            commands::auth_revoke_app_token,
            commands::ai_snapshot,
            commands::ai_save_config,
            commands::ai_chat,
            commands::ai_apply_suggested_schema,
        ])
        .run(tauri::generate_context!())
        .expect("error while running api_basement Desktop");
}

fn desktop_config_path() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let project_root = manifest_dir.parent().unwrap_or_else(|| Path::new("."));
    let candidates = [
        project_root.join("cloud.config.json"),
        PathBuf::from("../cloud.config.json"),
        PathBuf::from("./cloud.config.json"),
    ];

    candidates
        .into_iter()
        .find(|path| path.exists())
        .unwrap_or_else(|| project_root.join("cloud.config.json"))
}

fn reserve_local_port() -> SocketAddr {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))
        .expect("a free local port should be available");
    let port = listener
        .local_addr()
        .expect("reserved port should have a local address")
        .port();
    drop(listener);

    SocketAddr::from(([127, 0, 0, 1], port))
}

fn primary_disk_usage(disks: &sysinfo::Disks) -> Option<&sysinfo::Disk> {
    let writable_internal = disks
        .iter()
        .filter(|disk| !disk.is_read_only() && !disk.is_removable())
        .max_by_key(|disk| (disk.total_space(), disk.mount_point().to_string_lossy().len()));

    if writable_internal.is_some() {
        return writable_internal;
    }

    let internal = disks
        .iter()
        .filter(|disk| !disk.is_removable())
        .max_by_key(|disk| (disk.total_space(), disk.mount_point().to_string_lossy().len()));

    if internal.is_some() {
        return internal;
    }

    disks
        .iter()
        .max_by_key(|disk| (disk.total_space(), disk.mount_point().to_string_lossy().len()))
}

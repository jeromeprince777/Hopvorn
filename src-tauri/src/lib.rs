pub mod connection_manager;
pub mod diagnostics;
pub mod models;
pub mod networking;
pub mod providers;
pub mod server_discovery;
pub mod storage;

use crate::connection_manager::ConnectionController;
use crate::diagnostics::run_diagnostics;
use crate::models::{
    AppSettings, ConnectionStatus, CountrySummary, CustomProfile, DiagnosticsReport, VpnServer,
};
use crate::networking::windows_net::set_autostart;
use crate::providers::custom_ovpn::{import_custom_ovpn, remove_custom_ovpn};
use crate::server_discovery::summarize_countries;
use crate::storage::load_custom_profiles;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State};

pub struct AppState {
    pub controller: ConnectionController,
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    Ok(state.controller.get_status().await)
}

#[tauri::command]
async fn refresh_public_ip(
    state: State<'_, AppState>,
) -> Result<(Option<String>, Option<String>), String> {
    Ok(state.controller.refresh_public_ip().await)
}

#[tauri::command]
async fn list_servers(state: State<'_, AppState>) -> Result<Vec<VpnServer>, String> {
    Ok(state.controller.get_servers().await)
}

#[tauri::command]
async fn refresh_servers(
    state: State<'_, AppState>,
    probe_top: Option<bool>,
) -> Result<Vec<VpnServer>, String> {
    state
        .controller
        .refresh_servers(probe_top.unwrap_or(true))
        .await
}

#[tauri::command]
async fn probe_latencies(
    state: State<'_, AppState>,
    max_count: Option<usize>,
) -> Result<Vec<VpnServer>, String> {
    Ok(state
        .controller
        .probe_latencies(max_count.unwrap_or(32))
        .await)
}

#[tauri::command]
async fn list_countries(state: State<'_, AppState>) -> Result<Vec<CountrySummary>, String> {
    let servers = state.controller.get_servers().await;
    Ok(summarize_countries(&servers))
}

#[tauri::command]
async fn connect_auto(
    state: State<'_, AppState>,
    country_code: Option<String>,
) -> Result<ConnectionStatus, String> {
    state.controller.connect_auto(country_code).await
}

#[tauri::command]
async fn connect_server(
    state: State<'_, AppState>,
    server_id: String,
) -> Result<ConnectionStatus, String> {
    state.controller.connect_server_by_id(&server_id).await
}

#[tauri::command]
async fn disconnect(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    state.controller.disconnect().await
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.controller.get_settings().await)
}

#[tauri::command]
async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    set_autostart(settings.start_with_windows)?;
    state.controller.update_settings(settings).await
}

#[tauri::command]
async fn list_custom_profiles() -> Result<Vec<CustomProfile>, String> {
    Ok(load_custom_profiles())
}

#[tauri::command]
async fn import_ovpn_profile(
    state: State<'_, AppState>,
    name: String,
    ovpn_content: String,
    username: Option<String>,
    password: Option<String>,
) -> Result<CustomProfile, String> {
    let profile =
        import_custom_ovpn(&name, &ovpn_content, username, password).map_err(|e| e.to_string())?;
    let _ = state.controller.refresh_servers(false).await;
    Ok(profile)
}

#[tauri::command]
async fn remove_ovpn_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<bool, String> {
    let removed = remove_custom_ovpn(&profile_id);
    let _ = state.controller.refresh_servers(false).await;
    Ok(removed)
}

#[tauri::command]
async fn run_app_diagnostics(state: State<'_, AppState>) -> Result<DiagnosticsReport, String> {
    Ok(run_diagnostics(&state.controller).await)
}

#[tauri::command]
async fn cleanup_network_state(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    state.controller.disconnect().await
}

#[tauri::command]
async fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err("UAC elevation was cancelled or failed".into());
        }
        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Elevation is only supported on Windows".into())
    }
}

pub fn run() {
    let controller = ConnectionController::new();
    let startup_ctrl = controller.clone();

    tauri::Builder::default()
        .manage(AppState {
            controller: controller.clone(),
        })
        .setup(move |app| {
            let ctrl = startup_ctrl.clone();
            tauri::async_runtime::spawn(async move {
                ctrl.startup_recovery().await;
                let _ = ctrl.refresh_public_ip().await;
            });

            let show_item = MenuItem::with_id(app, "show", "Open Hopvorn", true, None::<&str>)?;
            let connect_item =
                MenuItem::with_id(app, "quick_connect", "Quick Connect", true, None::<&str>)?;
            let disconnect_item =
                MenuItem::with_id(app, "disconnect", "Disconnect", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Hopvorn", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[&show_item, &connect_item, &disconnect_item, &quit_item],
            )?;

            let tray_ctrl = controller.clone();
            let mut builder = TrayIconBuilder::new().menu(&menu).tooltip("Hopvorn VPN");
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
            builder
                .on_menu_event(move |app, event| {
                    let id = event.id().as_ref();
                    match id {
                        "show" => {
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                        "quick_connect" => {
                            let c = tray_ctrl.clone();
                            tauri::async_runtime::spawn(async move {
                                let country = c.get_settings().await.selected_country;
                                let _ = c.connect_auto(Some(country)).await;
                            });
                        }
                        "disconnect" => {
                            let c = tray_ctrl.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = c.disconnect().await;
                            });
                        }
                        "quit" => {
                            let c = tray_ctrl.clone();
                            let app_handle = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = c.disconnect().await;
                                app_handle.exit(0);
                            });
                        }
                        _ => {}
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            refresh_public_ip,
            list_servers,
            refresh_servers,
            probe_latencies,
            list_countries,
            connect_auto,
            connect_server,
            disconnect,
            get_settings,
            update_settings,
            list_custom_profiles,
            import_ovpn_profile,
            remove_ovpn_profile,
            run_app_diagnostics,
            cleanup_network_state,
            relaunch_as_admin,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Hopvorn");
}

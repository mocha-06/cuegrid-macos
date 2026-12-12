use crate::host::{self, AppState};
use mac_deck_shared::{Button, ConfiguredButton, DesktopSettings, InstalledApp, Report};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State};

struct Desktop {
    host: AppState,
    config: PathBuf,
    server_error: Arc<Mutex<Option<String>>>,
}

#[tauri::command]
async fn desktop_deck(state: State<'_, Desktop>) -> Result<Vec<Button>, String> {
    host::current_deck(&state.host)
        .await
        .map_err(|(_, report)| report.0.message)
}

#[tauri::command]
async fn desktop_icon(state: State<'_, Desktop>, id: String) -> Result<Option<String>, String> {
    Ok(host::button_icon(state.host.clone(), id).await)
}

#[tauri::command]
async fn desktop_run(
    state: State<'_, Desktop>,
    id: String,
    expected_muted: Option<bool>,
) -> Result<Report, String> {
    host::execute_button(&state.host, id, expected_muted, || Ok(()))
        .await
        .map_err(|(_, report)| report.0.message)
}

#[tauri::command]
fn desktop_settings(state: State<'_, Desktop>) -> DesktopSettings {
    let (buttons, origin, lan_enabled) = state.host.settings();
    DesktopSettings {
        buttons,
        origin,
        config_path: state.config.display().to_string(),
        lan_enabled,
        server_error: state.server_error.lock().unwrap().clone(),
    }
}

#[tauri::command]
async fn desktop_save(
    state: State<'_, Desktop>,
    buttons: Vec<ConfiguredButton>,
) -> Result<(), String> {
    let host = state.host.clone();
    let path = state.config.clone();
    tauri::async_runtime::spawn_blocking(move || host.save_buttons(&path, buttons))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn desktop_pair(state: State<'_, Desktop>) -> Result<String, String> {
    if let Some(error) = state.server_error.lock().unwrap().clone() {
        return Err(error);
    }
    Ok(state.host.new_pairing_code())
}

#[tauri::command]
async fn desktop_revoke(state: State<'_, Desktop>) -> Result<(), String> {
    let host = state.host.clone();
    tauri::async_runtime::spawn_blocking(move || host.revoke())
        .await
        .map_err(|error| error.to_string())?
}

fn installed_apps() -> Vec<InstalledApp> {
    let mut apps = crate::macos::installed_apps()
        .into_values()
        .map(|(app, _)| app)
        .collect::<Vec<_>>();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

#[tauri::command]
async fn desktop_apps() -> Result<Vec<InstalledApp>, String> {
    tauri::async_runtime::spawn_blocking(installed_apps)
        .await
        .map_err(|error| error.to_string())
}

pub fn run_desktop() -> tauri::Result<()> {
    tauri::Builder::default()
        .setup(|app| {
            let config = app.path().app_config_dir()?.join("deck.toml");
            let dir = config.parent().unwrap();
            std::fs::create_dir_all(dir)?;
            if !config.exists() {
                let initial = std::env::var_os("MAC_DECK_IMPORT").map(PathBuf::from);
                let contents = match initial {
                    Some(path) => host::import_config(&path)?,
                    None => include_str!("../deck.example.toml").to_owned(),
                };
                std::fs::write(&config, contents)?;
            }
            let host = host::load(&config)?;
            let mut assets = app.path().resource_dir()?.join("web");
            if cfg!(debug_assertions) && !assets.join("index.html").is_file() {
                assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/dist");
            }
            let server_error = Arc::new(Mutex::new(None));
            app.manage(Desktop {
                host: host.clone(),
                config,
                server_error: server_error.clone(),
            });
            tauri::async_runtime::spawn(async move {
                if let Err(error) = host::serve(host, assets).await {
                    let message = format!("Wi-Fiホストを起動できませんでした（{error}）");
                    eprintln!("{message}");
                    *server_error.lock().unwrap() = Some(message);
                }
            });
            let window = app
                .config()
                .app
                .windows
                .first()
                .ok_or("CueGridのウインドウ設定がありません")?;
            tauri::WebviewWindowBuilder::from_config(app, window)?
                .on_navigation(|url| {
                    url.scheme() == "tauri"
                        && url.host_str() == Some("localhost")
                        && matches!(url.path(), "/" | "/index.html")
                })
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_deck,
            desktop_icon,
            desktop_run,
            desktop_settings,
            desktop_save,
            desktop_pair,
            desktop_revoke,
            desktop_apps,
        ])
        .run(tauri::generate_context!())
}

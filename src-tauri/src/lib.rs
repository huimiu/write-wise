mod config;
mod keyboard;
mod rewriter;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
    Arc,
};
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

pub struct AppState {
    pub settings: Mutex<config::Settings>,
    pub monitoring_enabled: Arc<AtomicBool>,
}

// ── Tauri commands ──────────────────────────────────────────────

#[tauri::command]
async fn save_settings(
    state: tauri::State<'_, AppState>,
    settings: config::Settings,
) -> Result<(), String> {
    config::save_settings(&settings).map_err(|e| e.to_string())?;
    *state.settings.lock().unwrap() = settings;
    Ok(())
}

#[tauri::command]
async fn load_settings(state: tauri::State<'_, AppState>) -> Result<config::Settings, String> {
    Ok(state.settings.lock().unwrap().clone())
}

#[tauri::command]
async fn get_monitoring_status(state: tauri::State<'_, AppState>) -> Result<bool, String> {
    Ok(state.monitoring_enabled.load(Ordering::Relaxed))
}

#[tauri::command]
async fn toggle_monitoring(state: tauri::State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.monitoring_enabled.store(enabled, Ordering::Relaxed);
    Ok(())
}

// ── Rewrite flow ────────────────────────────────────────────────

fn perform_rewrite(app_handle: AppHandle) {
    let state = app_handle.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();

    if settings.endpoint.is_empty() || settings.api_key.is_empty() {
        log::warn!("Rewrite triggered but settings are incomplete");
        return;
    }

    tauri::async_runtime::spawn(async move {
        if let Err(e) = do_rewrite(settings).await {
            log::error!("Rewrite failed: {}", e);
        }
    });
}

async fn do_rewrite(settings: config::Settings) -> Result<(), String> {
    // Brief delay so the 3rd space keystroke finishes
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;

    // Step 1: Select all + Copy (blocking OS calls)
    let original_text = tokio::task::spawn_blocking(|| -> Result<String, String> {
        use arboard::Clipboard;
        use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};

        let mut enigo =
            Enigo::new(&EnigoSettings::default()).map_err(|e| format!("Enigo init: {}", e))?;

        #[cfg(target_os = "macos")]
        let modifier = Key::Meta;
        #[cfg(not(target_os = "macos"))]
        let modifier = Key::Control;

        // Select all
        enigo.key(modifier, Direction::Press).map_err(|e| e.to_string())?;
        enigo.key(Key::Unicode('a'), Direction::Click).map_err(|e| e.to_string())?;
        enigo.key(modifier, Direction::Release).map_err(|e| e.to_string())?;

        std::thread::sleep(std::time::Duration::from_millis(80));

        // Copy
        enigo.key(modifier, Direction::Press).map_err(|e| e.to_string())?;
        enigo.key(Key::Unicode('c'), Direction::Click).map_err(|e| e.to_string())?;
        enigo.key(modifier, Direction::Release).map_err(|e| e.to_string())?;

        std::thread::sleep(std::time::Duration::from_millis(120));

        // Read clipboard
        let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard: {}", e))?;
        let text = clipboard.get_text().map_err(|e| format!("Clipboard read: {}", e))?;

        Ok(text)
    })
    .await
    .map_err(|e| format!("Join error: {}", e))??;

    if original_text.trim().is_empty() {
        return Ok(());
    }

    // Step 2: Call Azure OpenAI
    let rewritten = rewriter::rewrite_text(&settings, &original_text)
        .await
        .map_err(|e| format!("API error: {}", e))?;

    // Step 3: Paste the rewritten text
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        use arboard::Clipboard;
        use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};

        // Write rewritten text to clipboard
        let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard: {}", e))?;
        clipboard
            .set_text(&rewritten)
            .map_err(|e| format!("Clipboard write: {}", e))?;

        let mut enigo =
            Enigo::new(&EnigoSettings::default()).map_err(|e| format!("Enigo init: {}", e))?;

        std::thread::sleep(std::time::Duration::from_millis(50));

        #[cfg(target_os = "macos")]
        let modifier = Key::Meta;
        #[cfg(not(target_os = "macos"))]
        let modifier = Key::Control;

        // Paste
        enigo.key(modifier, Direction::Press).map_err(|e| e.to_string())?;
        enigo.key(Key::Unicode('v'), Direction::Click).map_err(|e| e.to_string())?;
        enigo.key(modifier, Direction::Release).map_err(|e| e.to_string())?;

        Ok(())
    })
    .await
    .map_err(|e| format!("Join error: {}", e))??;

    Ok(())
}

// ── App entry ───────────────────────────────────────────────────

pub fn run() {
    let settings = config::load_settings().unwrap_or_default();
    let monitoring_enabled = Arc::new(AtomicBool::new(true));

    let app_state = AppState {
        settings: Mutex::new(settings),
        monitoring_enabled: monitoring_enabled.clone(),
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<()>();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            save_settings,
            load_settings,
            get_monitoring_status,
            toggle_monitoring,
        ])
        .setup(move |app| {
            // Start global keyboard listener
            keyboard::start_listener(tx, monitoring_enabled);

            // Build system tray
            setup_tray(app)?;

            // Spawn async task to handle rewrite triggers
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while rx.recv().await.is_some() {
                    perform_rewrite(app_handle.clone());
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            // Hide instead of close so the app keeps running in tray
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder};
    use tauri::tray::TrayIconBuilder;

    let toggle = MenuItemBuilder::with_id("toggle", "Pause Monitoring").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "Settings").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&toggle)
        .item(&settings_item)
        .separator()
        .item(&quit)
        .build()?;

    let _tray = TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .menu(&menu)
        .tooltip("WriteWise - AI Text Rewriter")
        .on_menu_event(move |app, event| {
            match event.id().as_ref() {
                "toggle" => {
                    let state = app.state::<AppState>();
                    let current = state.monitoring_enabled.load(Ordering::Relaxed);
                    state.monitoring_enabled.store(!current, Ordering::Relaxed);
                }
                "settings" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .build(app)?;

    Ok(())
}

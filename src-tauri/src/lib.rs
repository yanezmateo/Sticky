pub mod calibration;
pub mod commands;
pub mod drivers;
pub mod dsp;
pub mod engine;
pub mod hid;
pub mod macros;
pub mod output;
pub mod profiles;
pub mod tray;

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::commands::AppState;
use crate::drivers::hidhide::{install_panic_hook, HidHideGuard, HidHideManager};
use crate::engine::{EngineCmd, EngineHandle};
use crate::profiles::schema::compile_runtime_config;
use crate::profiles::store::ProfileStore;
use crate::profiles::watcher::WatcherHandle;

/// Argumento que añade el autostart de Windows para arrancar oculto en el tray.
const MINIMIZED_ARG: &str = "--minimized";

/// Cierre limpio e idempotente: detiene Watcher y Engine y restaura HidHide.
pub fn shutdown_app(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state
        .shutting_down
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    if let Some(watcher) = state.watcher.lock().unwrap_or_else(|e| e.into_inner()).take() {
        watcher.shutdown();
    }
    state.engine.shutdown();
    state.hidhide.unhide_on_normal_exit();
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .try_init();

    let hidhide = Arc::new(HidHideManager::new());
    install_panic_hook(&hidhide);
    hidhide.recover_dirty_session_on_startup();

    let store = ProfileStore::load_default();
    let initial_profile = store
        .settings()
        .active_profile_id
        .as_deref()
        .and_then(|id| store.find_by_id(id))
        .unwrap_or_else(|| store.default_profile())
        .clone();
    let initial_auto_hide = store.settings().auto_hide_dualsense;

    let revision = Arc::new(AtomicU64::new(1));
    let runtime_config = Arc::new(ArcSwap::from_pointee(compile_runtime_config(
        &initial_profile,
        1,
    )));
    let active_profile_id = Arc::new(Mutex::new(initial_profile.id.clone()));
    let store = Arc::new(Mutex::new(store));

    let engine = EngineHandle::spawn(Arc::clone(&runtime_config), Arc::clone(&hidhide));
    if initial_auto_hide {
        let _ = engine.send(EngineCmd::SetAutoHide(true));
    }

    let app_state = AppState {
        engine,
        hidhide: Arc::clone(&hidhide),
        _hidhide_guard: HidHideGuard(Arc::clone(&hidhide)),
        store,
        active_profile_id,
        runtime_config,
        revision,
        watcher: Mutex::new(None),
        correction_enabled: AtomicBool::new(true),
        shutting_down: AtomicBool::new(false),
    };
    let start_minimized_setting = {
        let s = app_state.store.lock().unwrap_or_else(|e| e.into_inner());
        s.settings().start_minimized
    };
    let launched_minimized = std::env::args().any(|a| a == MINIMIZED_ARG);
    let start_hidden = start_minimized_setting || launched_minimized;

    let app = tauri::Builder::default()
        // Debe ser el PRIMER plugin: enfoca la ventana existente en vez de duplicar proceso.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(move |app| {
            // Construir la ventana principal manualmente para poder usar un data_directory
            // alternativo de WebView2 si %LOCALAPPDATA% devuelve Acceso denegado (os error 5).
            if let Some(win_cfg) = app.config().app.windows.first() {
                let mut builder = tauri::WebviewWindowBuilder::from_config(app.handle(), win_cfg)?;
                let default_data_writable = app
                    .path()
                    .app_local_data_dir()
                    .ok()
                    .map(|p| crate::profiles::store::is_dir_writable(&p))
                    .unwrap_or(false);
                if !default_data_writable {
                    let fallback = crate::profiles::store::config_dir().join("webview2");
                    let _ = std::fs::create_dir_all(&fallback);
                    tracing::warn!(
                        "Sin permiso de escritura en %LOCALAPPDATA%; usando data_directory alternativo para WebView2: {}",
                        fallback.display()
                    );
                    builder = builder.data_directory(fallback);
                }
                builder.visible(!start_hidden).build()?;
            }
            if start_hidden {
                app.state::<AppState>().engine.set_window_visible(false);
            }
            tray::setup_tray(app.handle())?;

            let state = app.state::<AppState>();
            let watcher = WatcherHandle::spawn(
                Arc::clone(&state.store),
                Arc::clone(&state.active_profile_id),
                Arc::clone(&state.runtime_config),
                Arc::clone(&state.revision),
                state.engine.cmd_sender(),
                Some(app.handle().clone()),
            );
            *state.watcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(watcher);
            Ok(())
        })
        .on_window_event(|window, event| {
            let state = window.state::<AppState>();
            match event {
                WindowEvent::Resized(_) => {
                    let minimized = window.is_minimized().unwrap_or(false);
                    let visible = window.is_visible().unwrap_or(true);
                    state.engine.set_window_visible(visible && !minimized);
                }
                WindowEvent::Focused(true) => {
                    let minimized = window.is_minimized().unwrap_or(false);
                    state.engine.set_window_visible(!minimized);
                }
                WindowEvent::CloseRequested { api, .. } => {
                    tray::on_close_requested(window, api);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::subscribe_telemetry,
            commands::get_telemetry_snapshot,
            commands::get_active_profile,
            commands::update_active_profile,
            commands::set_correction_enabled,
            commands::set_output_mode,
            commands::set_led_color,
            commands::test_vibration,
            commands::set_demo_mode,
            commands::get_driver_status,
            commands::open_external_url,
            commands::install_drivers,
            commands::set_hidhide_cloaking,
            commands::hidhide_emergency_unhide,
            commands::list_profiles,
            commands::select_profile,
            commands::save_profile,
            commands::duplicate_profile,
            commands::delete_profile,
            commands::set_default_profile,
            commands::get_settings,
            commands::update_settings,
            commands::get_foreground_exe,
            commands::get_uipi_warning,
            commands::start_calibration_capture,
            commands::stop_calibration_capture,
            commands::drain_calibration_samples,
            commands::analyze_calibration_rest,
            commands::analyze_calibration_full,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Sticky");

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
            shutdown_app(app_handle);
        }
    });
}

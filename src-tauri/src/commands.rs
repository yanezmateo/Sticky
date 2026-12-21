//! Tauri commands expuestos al frontend (Fases 3 y 4).
//!
//! Expone control del Engine, telemetría a 60 Hz (`Channel`), LED RGB, test de
//! vibración, modo Demo / Simulador de Drift, drivers (ViGEmBus e HidHide),
//! CRUD de perfiles JSON, ajustes globales, proceso activo y aviso UIPI.

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::calibration::analyzer::{
    self, CircularityResult, HysteresisResult, RestResult, StickDiagnosis,
};
use crate::drivers::detector::{detect_drivers, DriverStatus};
use crate::drivers::hidhide::{HidHideGuard, HidHideManager, HidHideStatus};
use crate::drivers::installer::{
    install_drivers_blocking, is_allowed_external_url, DriverInstallResult, DriverTarget,
};
use crate::engine::{EngineCmd, EngineHandle, TelemetryFrame};
use crate::output::sendinput::UIPI_WARNING;
use crate::profiles::schema::{
    compile_runtime_config, AppSettings, OutputMode, Profile, RuntimeConfig,
};
use crate::profiles::store::ProfileStore;
use crate::profiles::watcher::{get_foreground_exe_name, WatcherHandle};

/// Estado global compartido por los Tauri commands.
pub struct AppState {
    pub engine: EngineHandle,
    pub hidhide: Arc<HidHideManager>,
    pub _hidhide_guard: HidHideGuard,
    /// Almacén persistente de perfiles y ajustes (`%APPDATA%\Sticky\`).
    pub store: Arc<Mutex<ProfileStore>>,
    pub active_profile_id: Arc<Mutex<String>>,
    /// Configuración compilada consumida lock-free por el hilo Engine.
    pub runtime_config: Arc<ArcSwap<RuntimeConfig>>,
    pub revision: Arc<AtomicU64>,
    /// Hilo Watcher (se inicializa dentro de `.setup()` para contar con `AppHandle`).
    pub watcher: Mutex<Option<WatcherHandle>>,
    /// Estado del switch maestro (compartido entre UI y menú del System Tray).
    pub correction_enabled: AtomicBool,
    /// Evita ejecutar la rutina de apagado más de una vez durante el cierre.
    pub shutting_down: AtomicBool,
}

/// Estado combinado de drivers + HidHide para el banner y ajustes de UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverFullStatus {
    pub drivers: DriverStatus,
    pub hidhide: HidHideStatus,
}

/// Respuesta de la instalación automática de drivers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallResponse {
    pub result: DriverInstallResult,
    pub status: DriverFullStatus,
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn publish_runtime_config(state: &AppState, profile: &Profile) {
    let rev = state.revision.fetch_add(1, Ordering::Relaxed) + 1;
    let compiled = compile_runtime_config(profile, rev);
    state.runtime_config.store(Arc::new(compiled));
    *state
        .active_profile_id
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = profile.id.clone();
    let _ = state.engine.send(EngineCmd::ForceOutputRefresh);
}

fn current_active_profile(state: &AppState) -> Profile {
    let active_id = state
        .active_profile_id
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    store
        .find_by_id(&active_id)
        .cloned()
        .unwrap_or_else(|| store.default_profile().clone())
}

// ---------------------------------------------------------------------------
// Telemetría y control del Engine (Fase 3)
// ---------------------------------------------------------------------------

/// Suscribe el frontend al stream de telemetría a 60 Hz vía Tauri `Channel`.
#[tauri::command]
pub fn subscribe_telemetry(channel: Channel<TelemetryFrame>, state: State<'_, AppState>) {
    let initial = state.engine.snapshot();
    let _ = channel.send(initial);
    state.engine.set_telemetry_channel(channel);
}

/// Devuelve un snapshot inmediato de telemetría.
#[tauri::command]
pub fn get_telemetry_snapshot(state: State<'_, AppState>) -> TelemetryFrame {
    state.engine.snapshot()
}

/// Devuelve el perfil activo actual.
#[tauri::command]
pub fn get_active_profile(state: State<'_, AppState>) -> Profile {
    current_active_profile(&state)
}

/// Reemplaza el perfil activo, lo persiste en disco y lo publica lock-free al Engine.
#[tauri::command]
pub fn update_active_profile(profile: Profile, state: State<'_, AppState>) -> Result<(), String> {
    let saved = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store.upsert_profile(profile).map_err(|e| e.to_string())?
    };
    publish_runtime_config(&state, &saved);
    Ok(())
}

/// Activa o pausa la corrección maestra (Switch maestro).
#[tauri::command]
pub fn set_correction_enabled(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.correction_enabled.store(enabled, Ordering::Relaxed);
    let r = state.engine.send(EngineCmd::SetCorrectionEnabled(enabled));
    crate::tray::refresh_menu(&app);
    r
}

/// Cambia dinámicamente el modo de salida virtual (Xbox 360 / DualShock 4).
#[tauri::command]
pub fn set_output_mode(mode: OutputMode, state: State<'_, AppState>) -> Result<(), String> {
    let mut prof = current_active_profile(&state);
    prof.output_mode = mode;
    let saved = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store.upsert_profile(prof).map_err(|e| e.to_string())?
    };
    publish_runtime_config(&state, &saved);
    Ok(())
}

/// Actualiza el color de la barra LED RGB y el modo indicador de batería.
#[tauri::command]
pub fn set_led_color(
    r: u8,
    g: u8,
    b: u8,
    battery_indicator: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut prof = current_active_profile(&state);
    prof.led_rgb = [r, g, b];
    prof.led_battery_indicator = battery_indicator;
    let saved = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store.upsert_profile(prof).map_err(|e| e.to_string())?
    };
    publish_runtime_config(&state, &saved);
    Ok(())
}

/// Dispara una prueba temporal de vibración en el DualSense físico.
#[tauri::command]
pub fn test_vibration(
    left: u8,
    right: u8,
    duration_ms: u32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.send(EngineCmd::TestRumble {
        left,
        right,
        duration_ms,
    })
}

/// Activa o desactiva el Modo Demo / Simulador de Drift (250 Hz en Rust usando el DSP real).
#[tauri::command]
pub fn set_demo_mode(enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.send(EngineCmd::SetDemoMode(enabled))
}

/// Comprueba el estado actual de ViGEmBus, HidHide y reglas activas.
#[tauri::command]
pub fn get_driver_status(state: State<'_, AppState>) -> DriverFullStatus {
    DriverFullStatus {
        drivers: detect_drivers(),
        hidhide: state.hidhide.status(),
    }
}

/// Activa o desactiva el ocultamiento seguro del DualSense físico mediante HidHide.
#[tauri::command]
pub fn set_hidhide_cloaking(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<HidHideStatus, String> {
    let _ = state.engine.send(EngineCmd::SetAutoHide(enabled));
    {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        let mut settings = store.settings().clone();
        settings.auto_hide_dualsense = enabled;
        let _ = store.update_settings(settings);
    }
    if enabled {
        state
            .hidhide
            .hide_dualsense(None, true)
            .map_err(|e| e.to_string())
    } else {
        state.hidhide.unhide_managed(true).map_err(|e| e.to_string())
    }
}

/// Abre de forma segura una URL oficial permitida en el navegador predeterminado.
#[tauri::command]
pub fn open_external_url(url: String, app: AppHandle) -> Result<(), String> {
    if !is_allowed_external_url(&url) {
        return Err(format!("URL externa no permitida: {url}"));
    }
    if app.opener().open_url(&url, None::<&str>).is_ok() {
        return Ok(());
    }
    Command::new("cmd")
        .args(["/C", "start", "", &url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("No se pudo abrir el navegador: {e}"))?;
    Ok(())
}

/// Descarga e instala automáticamente los drivers oficiales (ViGEmBus e/o HidHide).
#[tauri::command]
pub async fn install_drivers(
    target: DriverTarget,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DriverInstallResponse, String> {
    let app_for_progress = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        install_drivers_blocking(target, move |progress| {
            let _ = app_for_progress.emit("driver-install-progress", progress);
        })
    })
    .await
    .map_err(|e| format!("Error interno durante la instalación de drivers: {e}"))??;

    let status = DriverFullStatus {
        drivers: detect_drivers(),
        hidhide: state.hidhide.status(),
    };
    Ok(DriverInstallResponse { result, status })
}

/// Botón de emergencia: desactiva `--cloak-off` y limpia reglas de HidHide.
#[tauri::command]
pub fn hidhide_emergency_unhide(state: State<'_, AppState>) -> Result<HidHideStatus, String> {
    emergency_unhide_inner(&state)
}

/// Lógica compartida entre el command y el menú del tray.
pub fn emergency_unhide_inner(state: &AppState) -> Result<HidHideStatus, String> {
    let _ = state.engine.send(EngineCmd::SetAutoHide(false));
    {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        let mut settings = store.settings().clone();
        settings.auto_hide_dualsense = false;
        let _ = store.update_settings(settings);
    }
    state
        .hidhide
        .emergency_unhide_all()
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Gestión de Perfiles, Ajustes y Watcher (Fase 4)
// ---------------------------------------------------------------------------

/// Lista todos los perfiles guardados en `profiles.json`.
#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> Vec<Profile> {
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    store.profiles().to_vec()
}

/// Activa un perfil existente por ID, persiste la selección y lo publica al Engine.
#[tauri::command]
pub fn select_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Profile, String> {
    let p = select_profile_inner(&state, &id)?;
    crate::tray::refresh_menu(&app);
    Ok(p)
}

/// Lógica compartida entre el command y el menú del tray.
pub fn select_profile_inner(state: &AppState, id: &str) -> Result<Profile, String> {
    let profile = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        let prof = store
            .find_by_id(id)
            .cloned()
            .ok_or_else(|| format!("No se encontró el perfil '{id}'"))?;
        let mut settings = store.settings().clone();
        settings.active_profile_id = Some(prof.id.clone());
        let _ = store.update_settings(settings);
        prof
    };
    publish_runtime_config(state, &profile);
    Ok(profile)
}

/// Crea o actualiza un perfil y lo persiste. Si coincide con el perfil activo, recompila al instante.
#[tauri::command]
pub fn save_profile(
    profile: Profile,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Profile, String> {
    let saved = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store.upsert_profile(profile).map_err(|e| e.to_string())?
    };
    let is_active = *state
        .active_profile_id
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        == saved.id;
    if is_active {
        publish_runtime_config(&state, &saved);
    }
    crate::tray::refresh_menu(&app);
    Ok(saved)
}

/// Duplica un perfil existente con un nuevo nombre.
#[tauri::command]
pub fn duplicate_profile(
    id: String,
    new_name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Profile, String> {
    let r = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store
            .duplicate_profile(&id, &new_name)
            .map_err(|e| e.to_string())
    };
    crate::tray::refresh_menu(&app);
    r
}

/// Elimina un perfil. Si era el activo, cambia al perfil por defecto.
#[tauri::command]
pub fn delete_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Profile, String> {
    let next_active = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store.delete_profile(&id).map_err(|e| e.to_string())?;
        let current_id = state
            .active_profile_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if current_id == id {
            Some(store.default_profile().clone())
        } else {
            store.find_by_id(&current_id).cloned()
        }
    };
    let active = next_active.unwrap_or_else(|| current_active_profile(&state));
    if active.id
        != *state
            .active_profile_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    {
        publish_runtime_config(&state, &active);
    }
    crate::tray::refresh_menu(&app);
    Ok(active)
}

/// Marca un perfil existente como el perfil por defecto.
#[tauri::command]
pub fn set_default_profile(id: String, state: State<'_, AppState>) -> Result<Profile, String> {
    let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    store.set_default_profile(&id).map_err(|e| e.to_string())
}

/// Devuelve la configuración global (`settings.json`).
#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
    store.settings().clone()
}

/// Actualiza y persiste la configuración global (`settings.json`).
#[tauri::command]
pub fn update_settings(
    settings: AppSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let auto_hide = settings.auto_hide_dualsense;
    let want_autostart = settings.start_with_windows;
    let saved = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        store.update_settings(settings).map_err(|e| e.to_string())?
    };
    let _ = state.engine.send(EngineCmd::SetAutoHide(auto_hide));
    sync_autostart(&app, want_autostart);
    crate::tray::refresh_menu(&app);
    Ok(saved)
}

/// Alinea el registro de arranque de Windows con `start_with_windows`.
fn sync_autostart(app: &AppHandle, want: bool) {
    let manager = app.autolaunch();
    let current = manager.is_enabled().unwrap_or(false);
    if want != current {
        let r = if want { manager.enable() } else { manager.disable() };
        if let Err(e) = r {
            tracing::warn!("No se pudo cambiar el autostart: {e}");
        }
    }
}

/// Devuelve el nombre del ejecutable actualmente en primer plano (para diagnóstico/UI).
#[tauri::command]
pub fn get_foreground_exe() -> Option<String> {
    get_foreground_exe_name()
}

/// Devuelve el aviso informativo sobre aislamiento UIPI para la pestaña Binds y Macros.
#[tauri::command]
pub fn get_uipi_warning() -> &'static str {
    UIPI_WARNING
}

// ---------------------------------------------------------------------------
// Asistente de Calibración (Fase 5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationReport {
    pub rest: RestResult,
    pub hysteresis: HysteresisResult,
    pub circularity: CircularityResult,
    pub diagnosis: StickDiagnosis,
}

#[tauri::command]
pub fn start_calibration_capture(state: State<'_, AppState>) {
    state.engine.start_calibration_capture();
}

#[tauri::command]
pub fn stop_calibration_capture(state: State<'_, AppState>) {
    state.engine.stop_calibration_capture();
}

#[tauri::command]
pub fn drain_calibration_samples(stick: StickSide, state: State<'_, AppState>) -> Vec<[f32; 2]> {
    let raw = state.engine.drain_calibration_samples();
    raw.into_iter()
        .map(|(lx, ly, rx, ry)| match stick {
            StickSide::Left => [lx, ly],
            StickSide::Right => [rx, ry],
        })
        .collect()
}

#[tauri::command]
pub fn analyze_calibration_rest(samples: Vec<[f32; 2]>) -> RestResult {
    let tuples: Vec<(f32, f32)> = samples.into_iter().map(|s| (s[0], s[1])).collect();
    analyzer::analyze_rest(&tuples)
}

#[tauri::command]
pub fn analyze_calibration_full(
    rest_samples: Vec<[f32; 2]>,
    hysteresis_residuals: Vec<[f32; 2]>,
    circularity_samples: Vec<[f32; 2]>,
) -> CalibrationReport {
    let rest_t: Vec<(f32, f32)> = rest_samples.into_iter().map(|s| (s[0], s[1])).collect();
    let hyst_t: Vec<(f32, f32)> = hysteresis_residuals
        .into_iter()
        .map(|s| (s[0], s[1]))
        .collect();
    let circ_t: Vec<(f32, f32)> = circularity_samples
        .into_iter()
        .map(|s| (s[0], s[1]))
        .collect();

    let rest = analyzer::analyze_rest(&rest_t);
    let hysteresis = analyzer::analyze_hysteresis(&rest, &hyst_t);
    let circularity = analyzer::analyze_circularity(&circ_t);
    let diagnosis = analyzer::diagnose(&rest, &hysteresis);

    CalibrationReport {
        rest,
        hysteresis,
        circularity,
        diagnosis,
    }
}

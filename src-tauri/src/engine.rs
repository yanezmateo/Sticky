//! Loop principal en tiempo real: HID -> DSP -> Remap/Macros -> ViGEmBus + SendInput (Fase 4).
//!
//! Principios obligatorios (SecciÃ³n 3 y 12):
//! - Cero asignaciones (`String`, `Vec::push`, I/O de disco, `sleep`) en el hot loop.
//! - Prioridad de hilo elevada (`THREAD_PRIORITY_HIGHEST`).
//! - Lectura lock-free de `RuntimeConfig` vÃ­a `ArcSwap`.
//! - Rate-limit obligatorio de Output Reports (`<= 60 Hz` y solo ante cambios).
//! - HidHide se invoca Ãºnicamente en un worker separado vÃ­a `try_send` (nunca en el loop).
//! - Macros no bloqueantes (`Instant`) y liberaciÃ³n garantizada de teclas/botones al
//!   cambiar de perfil, pausar o desconectar.
//! - **Modo Demo / Simulador de Drift** corre a 250 Hz en Rust y pasa por el mismo
//!   `dsp::stick::process_stick` / `dsp::trigger::process_trigger` real.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use crossbeam_channel::{bounded, Receiver, Sender, TryRecvError};
use hidapi::HidApi;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tracing::{debug, info, warn};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};

use crate::drivers::hidhide::HidHideManager;
use crate::dsp::stick::{normalize, process_stick, StickFilterState};
use crate::dsp::trigger::process_trigger;
use crate::hid::dualsense::{
    discover, ordered_candidates, ChargeStatus, DualSense, DualSenseError, InputState, Transport,
};
use crate::hid::output::{OutputLimiter, OutputState};
use crate::macros::runner::MacroRunner;
use crate::output::sendinput::{send_kbm_events, DirectKbmTracker, KbmEventQueue};
use crate::output::vigem::{btn_bit, hid_buttons_to_input_mask, VirtualController, VirtualPadInput};
use crate::profiles::schema::{CompiledBind, CompiledProfile, InputButton, OutputMode, RuntimeConfig};

const READ_TIMEOUT_MS: i32 = 4;
const DEMO_TICK: Duration = Duration::from_millis(4); // 250 Hz
const TELEMETRY_INTERVAL: Duration = Duration::from_micros(16_667); // ~60 Hz
const HZ_WINDOW: Duration = Duration::from_millis(250);
const RECONNECT_INTERVAL: Duration = Duration::from_millis(750);
const CALIBRATION_QUEUE_CAP: usize = 4096;

/// Comandos enviados al hilo Engine (canal acotado, no bloqueante).
#[derive(Debug, Clone)]
pub enum EngineCmd {
    SetCorrectionEnabled(bool),
    SetDemoMode(bool),
    SetAutoHide(bool),
    TestRumble {
        left: u8,
        right: u8,
        duration_ms: u32,
    },
    ForceOutputRefresh,
    Shutdown,
}

/// CÃ³digo de error `Copy` (cero `String` dentro del hot loop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum EngineErrorCode {
    #[default]
    None,
    HidInitFailed,
    HidReadFailed,
    VigemMissing,
    VigemFailed,
    BtNotExtended,
}

impl EngineErrorCode {
    fn to_message(self) -> Option<String> {
        match self {
            Self::None => None,
            Self::HidInitFailed => Some("No se pudo inicializar hidapi".to_string()),
            Self::HidReadFailed => Some("Error de lectura HID en DualSense".to_string()),
            Self::VigemMissing => Some(
                "ViGEmBus no estÃ¡ instalado o activo. La lectura y calibraciÃ³n siguen funcionando."
                    .to_string(),
            ),
            Self::VigemFailed => Some("Error al enviar reportes al mando virtual ViGEmBus".to_string()),
            Self::BtNotExtended => Some(
                "El DualSense por Bluetooth no activÃ³ el reporte extendido 0x31".to_string(),
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum HotTransport {
    #[default]
    None,
    Usb,
    Bluetooth,
    Demo,
}

impl HotTransport {
    fn to_option_string(self) -> Option<String> {
        match self {
            Self::None => None,
            Self::Usb => Some("usb".to_string()),
            Self::Bluetooth => Some("bluetooth".to_string()),
            Self::Demo => Some("demo".to_string()),
        }
    }
}

/// Snapshot `Copy` actualizado en el hot loop sin ninguna asignaciÃ³n.
#[derive(Debug, Clone, Copy, Default)]
struct HotSnapshot {
    connected: bool,
    demo_mode: bool,
    is_edge: bool,
    transport: HotTransport,
    battery_percent: u8,
    charge_status: ChargeStatus,
    polling_hz: f32,
    correction_enabled: bool,
    output_mode: OutputMode,
    virtual_pad_active: bool,
    raw_lx: f32,
    raw_ly: f32,
    raw_rx: f32,
    raw_ry: f32,
    raw_lx_u8: u8,
    raw_ly_u8: u8,
    raw_rx_u8: u8,
    raw_ry_u8: u8,
    raw_l2: u8,
    raw_r2: u8,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    l2: u8,
    r2: u8,
    raw_buttons: u32,
    buttons: u32,
    rumble_left: u8,
    rumble_right: u8,
    error: EngineErrorCode,
}

/// Frame de telemetrÃ­a serializable enviado a React a 60 Hz vÃ­a Tauri `Channel`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TelemetryFrame {
    pub connected: bool,
    pub demo_mode: bool,
    pub is_edge: bool,
    pub transport: Option<String>,
    pub battery_percent: u8,
    pub charge_status: String,
    pub polling_hz: f32,
    pub correction_enabled: bool,
    pub output_mode: OutputMode,
    pub virtual_pad_active: bool,
    pub raw_lx: f32,
    pub raw_ly: f32,
    pub raw_rx: f32,
    pub raw_ry: f32,
    pub raw_lx_u8: u8,
    pub raw_ly_u8: u8,
    pub raw_rx_u8: u8,
    pub raw_ry_u8: u8,
    pub raw_l2: u8,
    pub raw_r2: u8,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub l2: u8,
    pub r2: u8,
    pub raw_buttons: u32,
    pub buttons: u32,
    pub rumble_left: u8,
    pub rumble_right: u8,
    pub active_error: Option<String>,
}

impl HotSnapshot {
    fn to_telemetry(&self) -> TelemetryFrame {
        let charge_status = match self.charge_status {
            ChargeStatus::Discharging => "discharging",
            ChargeStatus::Charging => "charging",
            ChargeStatus::Full => "full",
            ChargeStatus::Error => "error",
        };
        TelemetryFrame {
            connected: self.connected,
            demo_mode: self.demo_mode,
            is_edge: self.is_edge,
            transport: self.transport.to_option_string(),
            battery_percent: self.battery_percent,
            charge_status: charge_status.to_string(),
            polling_hz: self.polling_hz,
            correction_enabled: self.correction_enabled,
            output_mode: self.output_mode,
            virtual_pad_active: self.virtual_pad_active,
            raw_lx: self.raw_lx,
            raw_ly: self.raw_ly,
            raw_rx: self.raw_rx,
            raw_ry: self.raw_ry,
            raw_lx_u8: self.raw_lx_u8,
            raw_ly_u8: self.raw_ly_u8,
            raw_rx_u8: self.raw_rx_u8,
            raw_ry_u8: self.raw_ry_u8,
            raw_l2: self.raw_l2,
            raw_r2: self.raw_r2,
            lx: self.lx,
            ly: self.ly,
            rx: self.rx,
            ry: self.ry,
            l2: self.l2,
            r2: self.r2,
            raw_buttons: self.raw_buttons,
            buttons: self.buttons,
            rumble_left: self.rumble_left,
            rumble_right: self.rumble_right,
            active_error: self.error.to_message(),
        }
    }
}

/// Eventos hacia el worker de HidHide (evita ejecutar subprocesos en el Engine thread).
enum HidHideEvent {
    Hide { interface_path: String },
    Unhide,
    Shutdown,
}

/// Handle compartido en `AppState` para controlar el Engine y la telemetrÃ­a.
pub struct EngineHandle {
    cmd_tx: Sender<EngineCmd>,
    snapshot: Arc<Mutex<HotSnapshot>>,
    telemetry_channel: Arc<Mutex<Option<Channel<TelemetryFrame>>>>,
    window_visible: Arc<AtomicBool>,
    stop_telemetry: Arc<AtomicBool>,
    calibration_capture: Arc<AtomicBool>,
    calibration_rx: Mutex<Option<Receiver<(f32, f32, f32, f32)>>>,
    engine_thread: Mutex<Option<JoinHandle<()>>>,
    telemetry_thread: Mutex<Option<JoinHandle<()>>>,
    hidhide_thread: Mutex<Option<JoinHandle<()>>>,
    hidhide_tx: Sender<HidHideEvent>,
}

impl EngineHandle {
    pub fn spawn(
        runtime_config: Arc<ArcSwap<RuntimeConfig>>,
        hidhide: Arc<HidHideManager>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = bounded::<EngineCmd>(64);
        let (hidhide_tx, hidhide_rx) = bounded::<HidHideEvent>(16);
        let (cal_tx, cal_rx) = bounded::<(f32, f32, f32, f32)>(CALIBRATION_QUEUE_CAP);

        let snapshot = Arc::new(Mutex::new(HotSnapshot {
            correction_enabled: true,
            raw_lx_u8: 128,
            raw_ly_u8: 128,
            raw_rx_u8: 128,
            raw_ry_u8: 128,
            ..HotSnapshot::default()
        }));
        let telemetry_channel = Arc::new(Mutex::new(None::<Channel<TelemetryFrame>>));
        let window_visible = Arc::new(AtomicBool::new(true));
        let stop_telemetry = Arc::new(AtomicBool::new(false));
        let calibration_capture = Arc::new(AtomicBool::new(false));

        // Worker asÃ­ncrono para HidHide (fuera del hot loop)
        let hh_mgr = Arc::clone(&hidhide);
        let hidhide_thread = thread::Builder::new()
            .name("sticky-hidhide-worker".to_string())
            .spawn(move || hidhide_worker_loop(hh_mgr, hidhide_rx))
            .ok();

        // Hilo Engine principal (prioridad alta)
        let eng_snap = Arc::clone(&snapshot);
        let eng_cal_flag = Arc::clone(&calibration_capture);
        let eng_hh_tx = hidhide_tx.clone();
        let engine_thread = thread::Builder::new()
            .name("sticky-engine".to_string())
            .spawn(move || {
                engine_loop(
                    runtime_config,
                    cmd_rx,
                    eng_snap,
                    eng_hh_tx,
                    eng_cal_flag,
                    cal_tx,
                )
            })
            .expect("failed to spawn Sticky engine thread");

        // Hilo independiente de telemetrÃ­a a 60 Hz (solo si la ventana estÃ¡ visible)
        let tel_snap = Arc::clone(&snapshot);
        let tel_ch = Arc::clone(&telemetry_channel);
        let tel_vis = Arc::clone(&window_visible);
        let tel_stop = Arc::clone(&stop_telemetry);
        let telemetry_thread = thread::Builder::new()
            .name("sticky-telemetry".to_string())
            .spawn(move || telemetry_loop(tel_snap, tel_ch, tel_vis, tel_stop))
            .expect("failed to spawn Sticky telemetry thread");

        Self {
            cmd_tx,
            snapshot,
            telemetry_channel,
            window_visible,
            stop_telemetry,
            calibration_capture,
            calibration_rx: Mutex::new(Some(cal_rx)),
            engine_thread: Mutex::new(Some(engine_thread)),
            telemetry_thread: Mutex::new(Some(telemetry_thread)),
            hidhide_thread: Mutex::new(hidhide_thread),
            hidhide_tx,
        }
    }

    pub fn send(&self, cmd: EngineCmd) -> Result<(), String> {
        self.cmd_tx
            .try_send(cmd)
            .map_err(|e| format!("No se pudo enviar comando al engine: {e}"))
    }

    pub fn cmd_sender(&self) -> Sender<EngineCmd> {
        self.cmd_tx.clone()
    }

    pub fn set_telemetry_channel(&self, channel: Channel<TelemetryFrame>) {
        if let Ok(mut g) = self.telemetry_channel.lock() {
            *g = Some(channel);
        }
    }

    pub fn set_window_visible(&self, visible: bool) {
        self.window_visible.store(visible, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> TelemetryFrame {
        let snap = *self.snapshot.lock().unwrap_or_else(|e| e.into_inner());
        snap.to_telemetry()
    }

    pub fn set_calibration_capture(&self, enabled: bool) {
        self.calibration_capture.store(enabled, Ordering::Relaxed);
    }

    pub fn start_calibration_capture(&self) {
        self.calibration_capture.store(false, Ordering::Relaxed);
        if let Ok(g) = self.calibration_rx.lock() {
            if let Some(rx) = g.as_ref() {
                while rx.try_recv().is_ok() {}
            }
        }
        self.calibration_capture.store(true, Ordering::Relaxed);
    }

    pub fn stop_calibration_capture(&self) {
        self.calibration_capture.store(false, Ordering::Relaxed);
        if let Ok(g) = self.calibration_rx.lock() {
            if let Some(rx) = g.as_ref() {
                while rx.try_recv().is_ok() {}
            }
        }
    }

    pub fn drain_calibration_samples(&self) -> Vec<(f32, f32, f32, f32)> {
        if let Ok(g) = self.calibration_rx.lock() {
            if let Some(rx) = g.as_ref() {
                return rx.try_iter().collect();
            }
        }
        Vec::new()
    }

    pub fn take_calibration_receiver(&self) -> Option<Receiver<(f32, f32, f32, f32)>> {
        self.calibration_rx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn shutdown(&self) {
        self.stop_telemetry.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(EngineCmd::Shutdown);
        let _ = self.hidhide_tx.send(HidHideEvent::Shutdown);

        if let Some(h) = self
            .engine_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = h.join();
        }
        if let Some(h) = self
            .telemetry_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = h.join();
        }
        if let Some(h) = self
            .hidhide_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = h.join();
        }
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn hidhide_worker_loop(hidhide: Arc<HidHideManager>, rx: Receiver<HidHideEvent>) {
    while let Ok(ev) = rx.recv() {
        match ev {
            HidHideEvent::Hide { interface_path } => {
                if let Err(e) = hidhide.hide_dualsense(Some(&interface_path), true) {
                    debug!("HidHide auto-hide omitido: {e}");
                }
            }
            HidHideEvent::Unhide => {
                if let Err(e) = hidhide.unhide_managed(false) {
                    debug!("HidHide auto-unhide omitido: {e}");
                }
            }
            HidHideEvent::Shutdown => break,
        }
    }
}

fn telemetry_loop(
    snapshot: Arc<Mutex<HotSnapshot>>,
    channel: Arc<Mutex<Option<Channel<TelemetryFrame>>>>,
    window_visible: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(TELEMETRY_INTERVAL);
        if stop.load(Ordering::Relaxed) || !window_visible.load(Ordering::Relaxed) {
            continue;
        }
        let frame = match snapshot.try_lock() {
            Ok(g) => g.to_telemetry(),
            Err(_) => continue,
        };
        if let Ok(mut ch_guard) = channel.lock() {
            if let Some(ch) = ch_guard.as_ref() {
                if ch.send(frame).is_err() {
                    // Frontend recargÃ³ o cerrÃ³ la suscripciÃ³n.
                    *ch_guard = None;
                }
            }
        }
    }
}

#[inline]
fn publish_snapshot(shared: &Arc<Mutex<HotSnapshot>>, snap: &HotSnapshot) {
    if let Ok(mut g) = shared.try_lock() {
        *g = *snap;
    }
}

/// Aplica binds compilados (`Passthrough`, `Gamepad`, `Disabled`) y coherencia
/// analÃ³gica/digital en `L2Click`/`R2Click` (SecciÃ³n 8). Zero-alloc.
///
/// Las variantes `Key` y `Mouse` son gestionadas por `DirectKbmTracker`, y `Macro`
/// por `MacroRunner` usando `Instant`.
#[inline]
pub fn apply_compiled_binds(
    raw_buttons: u32,
    l2_analog: u8,
    r2_analog: u8,
    binds: &[CompiledBind; InputButton::COUNT],
) -> (u32, u8, u8) {
    let mut out_buttons = 0u32;
    let mut out_l2 = l2_analog;
    let mut out_r2 = r2_analog;

    let l2_idx = InputButton::L2Click.index();
    let r2_idx = InputButton::R2Click.index();

    if !matches!(binds[l2_idx], CompiledBind::Passthrough) {
        out_l2 = 0;
    }
    if !matches!(binds[r2_idx], CompiledBind::Passthrough) {
        out_r2 = 0;
    }

    for &btn in &InputButton::ALL {
        let idx = btn.index();
        let bit = 1u32 << idx;
        if raw_buttons & bit == 0 {
            continue;
        }
        match binds[idx] {
            CompiledBind::Passthrough => {
                out_buttons |= bit;
            }
            CompiledBind::Gamepad(target) => {
                let tbit = btn_bit(target);
                out_buttons |= tbit;
                if target == InputButton::L2Click {
                    out_l2 = 255;
                } else if target == InputButton::R2Click {
                    out_r2 = 255;
                }
            }
            CompiledBind::Disabled => {}
            // Gestionados por DirectKbmTracker y MacroRunner en el loop principal.
            CompiledBind::Key { .. } | CompiledBind::Mouse(_) | CompiledBind::Macro(_) => {}
        }
    }

    (out_buttons, out_l2, out_r2)
}

/// Calcula el color de la barra LED segÃºn estado de perfil y baterÃ­a.
#[inline]
fn compute_lightbar(profile: &CompiledProfile, battery_percent: u8, demo_mode: bool) -> [u8; 3] {
    if demo_mode {
        return [0, 210, 255];
    }
    if profile.led_battery_indicator {
        if battery_percent >= 60 {
            [34, 197, 94] // verde
        } else if battery_percent >= 30 {
            [250, 204, 21] // amarillo
        } else {
            [239, 68, 68] // rojo
        }
    } else {
        profile.led_rgb
    }
}

/// Genera una muestra cruda sintÃ©tica realista con drift en el stick derecho/izquierdo
/// para el Modo Demo (250 Hz), ejecutando luego el DSP real de Rust.
#[inline]
fn synthesize_demo_input(t_secs: f32) -> InputState {
    // Drift estÃ¡tico + micro-oscilaciÃ³n que cae dentro de la deadzone corregida
    // pero es claramente visible en la seÃ±al cruda.
    let drift_lx = 128.0 + 7.5 + (t_secs * 1.9).sin() * 2.5 + (t_secs * 7.3).cos() * 1.0;
    let drift_ly = 128.0 - 5.5 + (t_secs * 1.3).cos() * 2.0 + (t_secs * 6.1).sin() * 1.0;
    let drift_rx = 128.0 + 11.0 + (t_secs * 2.3).sin() * 3.0 + (t_secs * 9.1).sin() * 1.2;
    let drift_ry = 128.0 - 9.0 + (t_secs * 1.7).cos() * 2.8 + (t_secs * 5.7).cos() * 1.0;

    // Cada ~8 segundos simula un movimiento circular intencional de 2.5 segundos en LX/LY.
    let phase = t_secs % 8.0;
    let (lx, ly) = if phase > 5.5 {
        let a = (phase - 5.5) * 4.0;
        (128.0 + a.cos() * 90.0, 128.0 + a.sin() * 90.0)
    } else {
        (drift_lx, drift_ly)
    };

    InputState {
        lx: lx.round().clamp(0.0, 255.0) as u8,
        ly: ly.round().clamp(0.0, 255.0) as u8,
        rx: drift_rx.round().clamp(0.0, 255.0) as u8,
        ry: drift_ry.round().clamp(0.0, 255.0) as u8,
        l2: 0,
        r2: 0,
        buttons: 0,
        seq: ((t_secs * 250.0) as u8).wrapping_add(1),
        battery: crate::hid::dualsense::Battery {
            percent: 85,
            status: ChargeStatus::Discharging,
        },
        transport: Transport::Usb,
    }
}

struct PollingMeter {
    window_start: Instant,
    count: u32,
    hz: f32,
}

impl PollingMeter {
    fn new(now: Instant) -> Self {
        Self {
            window_start: now,
            count: 0,
            hz: 0.0,
        }
    }

    #[inline]
    fn tick(&mut self, now: Instant) -> f32 {
        self.count += 1;
        let elapsed = now.saturating_duration_since(self.window_start);
        if elapsed >= HZ_WINDOW {
            self.hz = self.count as f32 / elapsed.as_secs_f32();
            self.count = 0;
            self.window_start = now;
        }
        self.hz
    }

    #[inline]
    fn reset(&mut self, now: Instant) {
        self.window_start = now;
        self.count = 0;
        self.hz = 0.0;
    }
}

struct TestRumbleOverride {
    left: u8,
    right: u8,
    until: Instant,
}

#[derive(Debug, Clone, Copy, Default)]
struct LastPadState {
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    l2: u8,
    r2: u8,
    raw_buttons: u32,
    last_out_buttons: u32,
    last_out_l2: u8,
    last_out_r2: u8,
}

#[inline]
fn release_all_virtual_inputs(
    macro_runner: &mut MacroRunner,
    direct_kbm: &mut DirectKbmTracker,
    kbm_queue: &mut KbmEventQueue,
) {
    kbm_queue.clear();
    macro_runner.reset(kbm_queue);
    direct_kbm.release_all(kbm_queue);
    if !kbm_queue.is_empty() {
        let _ = send_kbm_events(kbm_queue.as_slice());
        kbm_queue.clear();
    }
}

fn engine_loop(
    runtime_config: Arc<ArcSwap<RuntimeConfig>>,
    cmd_rx: Receiver<EngineCmd>,
    snapshot: Arc<Mutex<HotSnapshot>>,
    hidhide_tx: Sender<HidHideEvent>,
    calibration_capture: Arc<AtomicBool>,
    cal_tx: Sender<(f32, f32, f32, f32)>,
) {
    // Elevar prioridad del hilo Engine (SecciÃ³n 3).
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }

    let mut hid_api = match HidApi::new() {
        Ok(api) => Some(api),
        Err(e) => {
            warn!("No se pudo inicializar HidApi: {e}");
            None
        }
    };

    let mut device: Option<DualSense> = None;
    let mut virtual_pad = VirtualController::new();
    let mut output_limiter = OutputLimiter::new();
    let mut left_filter = StickFilterState::default();
    let mut right_filter = StickFilterState::default();
    let mut direct_kbm = DirectKbmTracker::new();
    let mut macro_runner = MacroRunner::new();
    let mut kbm_queue = KbmEventQueue::new();
    let mut last_packet_at = Instant::now();
    let mut last_reconnect_at = Instant::now() - RECONNECT_INTERVAL;
    let mut hz_meter = PollingMeter::new(Instant::now());
    let demo_origin = Instant::now();

    let mut correction_enabled = true;
    let mut demo_mode = false;
    let mut auto_hide_enabled = false;
    let mut hidhide_hidden = false;
    let mut last_revision = runtime_config.load().revision;
    let mut last_active_correction = true;
    let mut last_battery_percent: u8 = 100;
    let mut last_pad_state = LastPadState::default();
    let mut test_rumble: Option<TestRumbleOverride> = None;
    let mut last_error = if hid_api.is_some() {
        EngineErrorCode::None
    } else {
        EngineErrorCode::HidInitFailed
    };
    let mut pending_cmd: Option<EngineCmd> = None;

    info!("Hilo Engine de Sticky iniciado");

    'main: loop {
        // 1. Drenar comandos pendientes sin bloquear (Ãºnico punto de manejo para evitar divergencias).
        loop {
            let next_cmd = match pending_cmd.take() {
                Some(cmd) => Ok(cmd),
                None => cmd_rx.try_recv(),
            };
            match next_cmd {
                Ok(cmd) => match cmd {
                    EngineCmd::SetCorrectionEnabled(en) => {
                        correction_enabled = en;
                        left_filter.reset();
                        right_filter.reset();
                        if !en {
                            release_all_virtual_inputs(
                                &mut macro_runner,
                                &mut direct_kbm,
                                &mut kbm_queue,
                            );
                            virtual_pad.disconnect();
                            if hidhide_hidden {
                                let _ = hidhide_tx.try_send(HidHideEvent::Unhide);
                                hidhide_hidden = false;
                            }
                        }
                    }
                    EngineCmd::SetDemoMode(en) => {
                        demo_mode = en;
                        left_filter.reset();
                        right_filter.reset();
                        hz_meter.reset(Instant::now());
                        if en {
                            release_all_virtual_inputs(
                                &mut macro_runner,
                                &mut direct_kbm,
                                &mut kbm_queue,
                            );
                            virtual_pad.disconnect();
                        }
                    }
                    EngineCmd::SetAutoHide(en) => {
                        auto_hide_enabled = en;
                        if !en && hidhide_hidden {
                            let _ = hidhide_tx.try_send(HidHideEvent::Unhide);
                            hidhide_hidden = false;
                        }
                    }
                    EngineCmd::TestRumble {
                        left,
                        right,
                        duration_ms,
                    } => {
                        let dur = Duration::from_millis(duration_ms.clamp(50, 5000) as u64);
                        test_rumble = Some(TestRumbleOverride {
                            left,
                            right,
                            until: Instant::now() + dur,
                        });
                        output_limiter.invalidate();
                    }
                    EngineCmd::ForceOutputRefresh => {
                        output_limiter.invalidate();
                    }
                    EngineCmd::Shutdown => break 'main,
                },
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'main,
            }
        }

        // 2. Leer configuraciÃ³n compilada actual (lock-free).
        let config = runtime_config.load();
        let profile = &config.profile;
        let macros = &config.macros;
        let active_correction = correction_enabled && profile.enabled;

        // Si cambiÃ³ el perfil activo o se pausÃ³ la correcciÃ³n, liberar teclas/macros de forma segura.
        if config.revision != last_revision {
            last_revision = config.revision;
            release_all_virtual_inputs(&mut macro_runner, &mut direct_kbm, &mut kbm_queue);
            left_filter.reset();
            right_filter.reset();
            output_limiter.invalidate();
        }
        if last_active_correction && !active_correction {
            release_all_virtual_inputs(&mut macro_runner, &mut direct_kbm, &mut kbm_queue);
        }
        last_active_correction = active_correction;

        // 3. Modo Demo / Simulador de Drift (250 Hz usando el DSP real).
        if demo_mode {
            let now = Instant::now();
            let dt = now
                .saturating_duration_since(last_packet_at)
                .as_secs_f32()
                .clamp(0.0005, 0.05);
            last_packet_at = now;

            let raw = synthesize_demo_input(now.saturating_duration_since(demo_origin).as_secs_f32());
            let (raw_lx, raw_ly) = (normalize(raw.lx), normalize(raw.ly));
            let (raw_rx, raw_ry) = (normalize(raw.rx), normalize(raw.ry));
            if calibration_capture.load(Ordering::Relaxed) {
                let _ = cal_tx.try_send((raw_lx, raw_ly, raw_rx, raw_ry));
            }

            let (lx, ly, rx, ry, l2, r2, l2_dig, r2_dig) = if active_correction {
                let (lx, ly) = process_stick(raw.lx, raw.ly, &profile.left_stick, &mut left_filter, dt);
                let (rx, ry) =
                    process_stick(raw.rx, raw.ry, &profile.right_stick, &mut right_filter, dt);
                let (l2, l2d) = process_trigger(raw.l2, &profile.l2);
                let (r2, r2d) = process_trigger(raw.r2, &profile.r2);
                (lx, ly, rx, ry, l2, r2, l2d, r2d)
            } else {
                (raw_lx, raw_ly, raw_rx, raw_ry, raw.l2, raw.r2, raw.l2 > 0, raw.r2 > 0)
            };

            let mapped_buttons = hid_buttons_to_input_mask(raw.buttons, l2_dig, r2_dig);
            let hz = hz_meter.tick(now);

            let snap = HotSnapshot {
                connected: false,
                demo_mode: true,
                is_edge: false,
                transport: HotTransport::Demo,
                battery_percent: raw.battery.percent,
                charge_status: raw.battery.status,
                polling_hz: hz,
                correction_enabled: active_correction,
                output_mode: profile.output_mode,
                virtual_pad_active: false,
                raw_lx,
                raw_ly,
                raw_rx,
                raw_ry,
                raw_lx_u8: raw.lx,
                raw_ly_u8: raw.ly,
                raw_rx_u8: raw.rx,
                raw_ry_u8: raw.ry,
                raw_l2: raw.l2,
                raw_r2: raw.r2,
                lx,
                ly,
                rx,
                ry,
                l2,
                r2,
                raw_buttons: mapped_buttons,
                buttons: mapped_buttons,
                rumble_left: 0,
                rumble_right: 0,
                error: EngineErrorCode::None,
            };
            publish_snapshot(&snapshot, &snap);

            // Espera interrumpible por comandos en vez de thread::sleep().
            if let Ok(cmd) = cmd_rx.recv_timeout(DEMO_TICK) {
                pending_cmd = Some(cmd);
            }
            continue;
        }

        // 4. Si no hay mando abierto, intentar descubrimiento periÃ³dico.
        if device.is_none() {
            let now = Instant::now();
            if now.saturating_duration_since(last_reconnect_at) >= RECONNECT_INTERVAL {
                last_reconnect_at = now;
                if hid_api.is_none() {
                    hid_api = HidApi::new().ok();
                }
                if let Some(ref mut api) = hid_api {
                    let _ = api.refresh_devices();
                    let cands = discover(api);
                    let ordered = ordered_candidates(&cands);
                    if !ordered.is_empty() {
                        let mut open_err: Option<EngineErrorCode> = None;
                        for cand in ordered {
                            match DualSense::open(api, cand) {
                                Ok(ds) => {
                                    info!(
                                        "DualSense conectado ({:?}, PID={:#06x})",
                                        ds.transport, ds.product_id
                                    );
                                    output_limiter.invalidate();
                                    left_filter.reset();
                                    right_filter.reset();
                                    hz_meter.reset(Instant::now());
                                    last_packet_at = Instant::now();
                                    last_error = EngineErrorCode::None;

                                    if auto_hide_enabled && active_correction {
                                        let path = cand.path.to_string_lossy().into_owned();
                                        let _ = hidhide_tx.try_send(HidHideEvent::Hide {
                                            interface_path: path,
                                        });
                                        hidhide_hidden = true;
                                    }

                                    device = Some(ds);
                                    open_err = None;
                                    break;
                                }
                                Err(DualSenseError::BluetoothNotExtended) => {
                                    debug!("DualSense BT no activÃ³ reporte 0x31; probando siguiente candidato");
                                    open_err = Some(EngineErrorCode::BtNotExtended);
                                }
                                Err(e) => {
                                    debug!("No se pudo abrir candidato DualSense ({:?}): {e}", cand.transport);
                                    open_err = Some(EngineErrorCode::HidReadFailed);
                                }
                            }
                        }
                        if let Some(err) = open_err {
                            last_error = err;
                        }
                    }
                } else {
                    last_error = EngineErrorCode::HidInitFailed;
                }
            }

            if device.is_none() {
                let snap = HotSnapshot {
                    connected: false,
                    demo_mode: false,
                    correction_enabled: active_correction,
                    output_mode: profile.output_mode,
                    virtual_pad_active: virtual_pad.is_active(),
                    raw_lx_u8: 128,
                    raw_ly_u8: 128,
                    raw_rx_u8: 128,
                    raw_ry_u8: 128,
                    error: last_error,
                    ..HotSnapshot::default()
                };
                publish_snapshot(&snapshot, &snap);

                // Esperar comando o siguiente ciclo de descubrimiento sin quemar CPU.
                if let Ok(cmd) = cmd_rx.recv_timeout(Duration::from_millis(50)) {
                    pending_cmd = Some(cmd);
                }
                continue;
            }
        }

        // 5. Lectura HID del DualSense (read_timeout de 4 ms, sin sleep).
        let read_result = device.as_mut().unwrap().read_input(READ_TIMEOUT_MS);
        let now = Instant::now();

        let (raw_opt, is_edge, transport) = {
            let ds = device.as_ref().unwrap();
            (read_result, ds.is_edge(), ds.transport)
        };

        match raw_opt {
            Ok(Some(raw)) => {
                let dt = now
                    .saturating_duration_since(last_packet_at)
                    .as_secs_f32()
                    .clamp(0.0005, 0.05);
                last_packet_at = now;

                let (raw_lx, raw_ly) = (normalize(raw.lx), normalize(raw.ly));
                let (raw_rx, raw_ry) = (normalize(raw.rx), normalize(raw.ry));
                if calibration_capture.load(Ordering::Relaxed) {
                    let _ = cal_tx.try_send((raw_lx, raw_ly, raw_rx, raw_ry));
                }

                let (lx, ly, rx, ry, l2, r2, l2_dig, r2_dig) = if active_correction {
                    let (lx, ly) =
                        process_stick(raw.lx, raw.ly, &profile.left_stick, &mut left_filter, dt);
                    let (rx, ry) =
                        process_stick(raw.rx, raw.ry, &profile.right_stick, &mut right_filter, dt);
                    let (l2, l2d) = process_trigger(raw.l2, &profile.l2);
                    let (r2, r2d) = process_trigger(raw.r2, &profile.r2);
                    (lx, ly, rx, ry, l2, r2, l2d, r2d)
                } else {
                    (raw_lx, raw_ly, raw_rx, raw_ry, raw.l2, raw.r2, raw.l2 > 0, raw.r2 > 0)
                };

                let base_buttons = hid_buttons_to_input_mask(raw.buttons, l2_dig, r2_dig);
                let (mut out_buttons, mut out_l2, mut out_r2) = if active_correction {
                    apply_compiled_binds(base_buttons, l2, r2, &profile.binds)
                } else {
                    (base_buttons, l2, r2)
                };

                // Remapeos directos a teclado/mouse + motor de macros no bloqueante.
                if active_correction {
                    kbm_queue.clear();
                    direct_kbm.update(base_buttons, &profile.binds, &mut kbm_queue);
                    macro_runner.tick(
                        now,
                        base_buttons,
                        &profile.binds,
                        macros,
                        &mut out_buttons,
                        &mut out_l2,
                        &mut out_r2,
                        &mut kbm_queue,
                    );
                    if !kbm_queue.is_empty() {
                        let _ = send_kbm_events(kbm_queue.as_slice());
                        kbm_queue.clear();
                    }
                }

                last_battery_percent = raw.battery.percent;
                last_pad_state = LastPadState {
                    lx,
                    ly,
                    rx,
                    ry,
                    l2,
                    r2,
                    raw_buttons: base_buttons,
                    last_out_buttons: out_buttons,
                    last_out_l2: out_l2,
                    last_out_r2: out_r2,
                };

                // Salida virtual ViGEmBus (solo si correcciÃ³n estÃ¡ activa).
                let mut vigem_err = EngineErrorCode::None;
                if active_correction {
                    let vinput = VirtualPadInput {
                        lx,
                        ly,
                        rx,
                        ry,
                        l2: out_l2,
                        r2: out_r2,
                        buttons: out_buttons,
                    };
                    if let Err(e) = virtual_pad.submit(profile.output_mode, &vinput) {
                        vigem_err = match e {
                            vigem_rust::ClientError::Bus(vigem_rust::BusError::BusNotFound {
                                ..
                            }) => EngineErrorCode::VigemMissing,
                            _ => EngineErrorCode::VigemFailed,
                        };
                    }
                } else if virtual_pad.is_active() {
                    virtual_pad.disconnect();
                }

                // Rumble passthrough o override temporal de Test Rumble.
                let (mut rumble_left, mut rumble_right) = virtual_pad.rumble();
                if let Some(ref ov) = test_rumble {
                    if now < ov.until {
                        rumble_left = ov.left;
                        rumble_right = ov.right;
                    } else {
                        test_rumble = None;
                    }
                }

                // Output Report DualSense con rate-limit <= 60 Hz y solo ante cambios.
                let desired_out = OutputState {
                    lightbar: compute_lightbar(&profile, raw.battery.percent, false),
                    player_leds: 0x04,
                    rumble_right,
                    rumble_left,
                };
                if output_limiter.should_send(&desired_out, now) {
                    if let Err(e) = device.as_mut().unwrap().send_output(&desired_out) {
                        debug!("Error enviando Output Report al DualSense: {e}");
                    }
                }

                let hz = hz_meter.tick(now);
                last_error = vigem_err;

                let snap = HotSnapshot {
                    connected: true,
                    demo_mode: false,
                    is_edge,
                    transport: match transport {
                        Transport::Usb => HotTransport::Usb,
                        Transport::Bluetooth => HotTransport::Bluetooth,
                    },
                    battery_percent: raw.battery.percent,
                    charge_status: raw.battery.status,
                    polling_hz: hz,
                    correction_enabled: active_correction,
                    output_mode: profile.output_mode,
                    virtual_pad_active: virtual_pad.is_active(),
                    raw_lx,
                    raw_ly,
                    raw_rx,
                    raw_ry,
                    raw_lx_u8: raw.lx,
                    raw_ly_u8: raw.ly,
                    raw_rx_u8: raw.rx,
                    raw_ry_u8: raw.ry,
                    raw_l2: raw.l2,
                    raw_r2: raw.r2,
                    lx,
                    ly,
                    rx,
                    ry,
                    l2: out_l2,
                    r2: out_r2,
                    raw_buttons: base_buttons,
                    buttons: out_buttons,
                    rumble_left,
                    rumble_right,
                    error: vigem_err,
                };
                publish_snapshot(&snapshot, &snap);
            }
            Ok(None) => {
                // Timeout normal de 4 ms: avanzar macros activas (Turbo/Sequence) sin bloquear.
                if active_correction && macro_runner.has_active() {
                    let (mut out_buttons, mut out_l2, mut out_r2) = apply_compiled_binds(
                        last_pad_state.raw_buttons,
                        last_pad_state.l2,
                        last_pad_state.r2,
                        &profile.binds,
                    );
                    kbm_queue.clear();
                    macro_runner.tick(
                        now,
                        last_pad_state.raw_buttons,
                        &profile.binds,
                        macros,
                        &mut out_buttons,
                        &mut out_l2,
                        &mut out_r2,
                        &mut kbm_queue,
                    );
                    if !kbm_queue.is_empty() {
                        let _ = send_kbm_events(kbm_queue.as_slice());
                        kbm_queue.clear();
                    }
                    if out_buttons != last_pad_state.last_out_buttons
                        || out_l2 != last_pad_state.last_out_l2
                        || out_r2 != last_pad_state.last_out_r2
                    {
                        last_pad_state.last_out_buttons = out_buttons;
                        last_pad_state.last_out_l2 = out_l2;
                        last_pad_state.last_out_r2 = out_r2;
                        let vinput = VirtualPadInput {
                            lx: last_pad_state.lx,
                            ly: last_pad_state.ly,
                            rx: last_pad_state.rx,
                            ry: last_pad_state.ry,
                            l2: out_l2,
                            r2: out_r2,
                            buttons: out_buttons,
                        };
                        let _ = virtual_pad.submit(profile.output_mode, &vinput);
                    }
                }

                // Actualizar rumble de prueba si expira o LED pendiente.
                if let Some(ref ov) = test_rumble {
                    if now >= ov.until {
                        test_rumble = None;
                        let (rl, rr) = virtual_pad.rumble();
                        let desired_out = OutputState {
                            lightbar: compute_lightbar(profile, last_battery_percent, false),
                            player_leds: 0x04,
                            rumble_right: rr,
                            rumble_left: rl,
                        };
                        if output_limiter.should_send(&desired_out, now) {
                            let _ = device.as_mut().unwrap().send_output(&desired_out);
                        }
                    }
                }
            }
            Err(DualSenseError::ShortBluetoothReport) => {
                // Reporte corto transitorio en BT: forzar reapertura para leer Feature 0x05.
                warn!("Recibido reporte BT corto 0x01; reabriendo mando para activar 0x31");
                release_all_virtual_inputs(&mut macro_runner, &mut direct_kbm, &mut kbm_queue);
                device = None;
                last_error = EngineErrorCode::BtNotExtended;
            }
            Err(DualSenseError::UnknownReport(_)) => {
                // Ignorar reportes auxiliares inesperados sin desconectar.
            }
            Err(e) => {
                warn!("DualSense desconectado o error HID: {e}");
                release_all_virtual_inputs(&mut macro_runner, &mut direct_kbm, &mut kbm_queue);
                device = None;
                virtual_pad.disconnect();
                left_filter.reset();
                right_filter.reset();
                hz_meter.reset(now);
                last_error = EngineErrorCode::HidReadFailed;
                if hidhide_hidden {
                    let _ = hidhide_tx.try_send(HidHideEvent::Unhide);
                    hidhide_hidden = false;
                }
            }
        }
    }

    // Limpieza segura al detener el Engine.
    release_all_virtual_inputs(&mut macro_runner, &mut direct_kbm, &mut kbm_queue);
    if let Some(mut ds) = device.take() {
        let stop_out = OutputState {
            lightbar: [0, 0, 0],
            player_leds: 0,
            rumble_right: 0,
            rumble_left: 0,
        };
        let _ = ds.send_output(&stop_out);
    }
    virtual_pad.disconnect();
    if hidhide_hidden {
        let _ = hidhide_tx.try_send(HidHideEvent::Unhide);
    }
    info!("Hilo Engine de Sticky detenido limpiamente");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_binds_passthrough_remap_and_disabled() {
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        binds[InputButton::Cross.index()] = CompiledBind::Disabled;
        binds[InputButton::PaddleLeft.index()] = CompiledBind::Gamepad(InputButton::Circle);

        let raw = btn_bit(InputButton::Cross) | btn_bit(InputButton::PaddleLeft) | btn_bit(InputButton::L1);
        let (out, l2, r2) = apply_compiled_binds(raw, 120, 80, &binds);

        assert_eq!(out & btn_bit(InputButton::Cross), 0);
        assert_ne!(out & btn_bit(InputButton::Circle), 0);
        assert_ne!(out & btn_bit(InputButton::L1), 0);
        assert_eq!((l2, r2), (120, 80));
    }

    #[test]
    fn l2_r2_analog_coherence_when_remapped() {
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        // Remapear L2Click -> Cross debe anular el eje analÃ³gico L2.
        binds[InputButton::L2Click.index()] = CompiledBind::Gamepad(InputButton::Cross);
        // Remapear Square -> R2Click debe forzar el eje analÃ³gico R2 a 255.
        binds[InputButton::Square.index()] = CompiledBind::Gamepad(InputButton::R2Click);

        let raw = btn_bit(InputButton::L2Click) | btn_bit(InputButton::Square);
        let (out, l2, r2) = apply_compiled_binds(raw, 200, 0, &binds);

        assert_ne!(out & btn_bit(InputButton::Cross), 0);
        assert_ne!(out & btn_bit(InputButton::R2Click), 0);
        assert_eq!(l2, 0, "L2 analÃ³gico debe anularse si L2Click fue remapeado");
        assert_eq!(r2, 255, "R2 analÃ³gico debe valer 255 si otro botÃ³n apunta a R2Click");
    }

    #[test]
    fn demo_mode_drift_is_filtered_by_real_dsp() {
        let mut profile = CompiledProfile::default();
        // Ajustar deadzone suficiente para el drift sintÃ©tico del modo Demo (~0.10).
        profile.right_stick.deadzone_x = 0.14;
        profile.right_stick.deadzone_y = 0.14;

        let mut st = StickFilterState::default();
        let raw = synthesize_demo_input(1.0);
        let (raw_rx, raw_ry) = (normalize(raw.rx), normalize(raw.ry));
        assert!(raw_rx.hypot(raw_ry) > 0.05, "el modo demo debe producir drift crudo visible");

        let (cx, cy) = process_stick(raw.rx, raw.ry, &profile.right_stick, &mut st, 0.004);
        assert_eq!((cx, cy), (0.0, 0.0), "el DSP real debe cancelar el drift sintÃ©tico en reposo");
    }
}

//! Gestión segura de HidHide (Fase 3).
//!
//! - Convierte el *Device Interface Path* de `hidapi` (`\\?\hid#...#{guid}`) al
//!   **PnP `deviceInstancePath`** (`HID\VID_054C&PID_0CE6...`) usando
//!   `HidHideCLI.exe --dev-gaming` (y fallback determinístico).
//! - Registra siempre `sticky.exe` en whitelist (`--app-reg`) **antes** de
//!   ocultar el DualSense físico (`--dev-hide` + `--cloak-on`).
//! - Persiste `hidhide_active.lock` en `%APPDATA%\Sticky\` para detectar y
//!   restaurar sesiones interrumpidas.
//! - Nunca debe invocarse desde el hot loop de lectura HID del Engine.

use std::collections::BTreeSet;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tracing::{error, info, warn};

use super::detector::find_hidhide_cli;

/// Flag de creación de proceso Win32 para ocultar ventana de consola de `HidHideCLI.exe`.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LOCK_FILE_NAME: &str = "hidhide_active.lock";

static PANIC_MANAGER: OnceLock<Weak<HidHideManager>> = OnceLock::new();
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

pub const ALREADY_OPEN_WARNING: &str =
    "HidHide solo intercepta nuevas conexiones al mando. Si un juego o joy.cpl ya estaba abierto, reinícialo o reconecta el mando para evitar doble entrada.";

#[derive(Debug, Error)]
pub enum HidHideError {
    #[error("HidHideCLI.exe no encontrado. Instala HidHide desde GitHub releases.")]
    CliNotFound,
    #[error("Se requieren permisos de Administrador para modificar las reglas de HidHide. Acepta el aviso UAC o reinicia Sticky como Administrador.")]
    ElevationRequired,
    #[error("No se pudo determinar la ruta del ejecutable actual: {0}")]
    CurrentExe(String),
    #[error("Error ejecutando HidHideCLI: {0}")]
    CommandFailed(String),
    #[error("No se encontró ningún deviceInstancePath válido para el DualSense.")]
    DeviceInstanceNotFound,
    #[error("Error de E/S en el archivo de bloqueo de HidHide: {0}")]
    Io(#[from] std::io::Error),
}

/// Dispositivo reportado por `HidHideCLI.exe --dev-gaming`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevGamingDevice {
    pub device_instance_path: String,
    pub friendly_name: Option<String>,
    pub present: bool,
}

/// Estado persistido en `%APPDATA%\Sticky\hidhide_active.lock`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct LockState {
    hidden_paths: Vec<String>,
    exe_path: Option<String>,
}

/// Estado visible de HidHide expuesto a la UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HidHideStatus {
    pub available: bool,
    pub cloaking_active: bool,
    pub hidden_paths: Vec<String>,
    pub whitelisted_exe: Option<String>,
    pub dirty_session_recovered: bool,
    pub dirty_session_pending: bool,
    pub warning: Option<String>,
    pub last_error: Option<String>,
}

impl Default for HidHideStatus {
    fn default() -> Self {
        Self {
            available: find_hidhide_cli().is_some(),
            cloaking_active: false,
            hidden_paths: Vec::new(),
            whitelisted_exe: None,
            dirty_session_recovered: false,
            dirty_session_pending: false,
            warning: None,
            last_error: None,
        }
    }
}

struct HidHideInner {
    cloaking_active: bool,
    hidden_paths: BTreeSet<String>,
    whitelisted_exe: Option<String>,
    dirty_session_recovered: bool,
    dirty_session_pending: bool,
    warning: Option<String>,
    last_error: Option<String>,
}

impl Default for HidHideInner {
    fn default() -> Self {
        Self {
            cloaking_active: false,
            hidden_paths: BTreeSet::new(),
            whitelisted_exe: None,
            dirty_session_recovered: false,
            dirty_session_pending: false,
            warning: None,
            last_error: None,
        }
    }
}

/// Ruta `%APPDATA%\Sticky\` (delegada a `profiles::store::config_dir()` para
/// compartir el mismo fallback si `%APPDATA%` no es escribible).
pub fn appdata_dir() -> PathBuf {
    crate::profiles::store::config_dir()
}

fn lock_file_path() -> PathBuf {
    appdata_dir().join(LOCK_FILE_NAME)
}

/// Quita prefijo extendido `\\?\` o `\\.\` si existe.
fn strip_win32_prefix(path: &str) -> &str {
    path.strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix(r"\\.\"))
        .unwrap_or(path)
}

/// Convierte un *Device Interface Path* de `hidapi`
/// (`\\?\hid#vid_054c&pid_0ce6&mi_03#7&abc&0&0000#{4d1e55b2-...}`)
/// al PnP *Device Instance Path* (`HID\VID_054C&PID_0CE6&MI_03\7&ABC&0&0000`).
///
/// Preserva cualquier GUID intermedio de Bluetooth (`{00001124-...}`).
pub fn interface_path_to_instance_path(interface_path: &str) -> Option<String> {
    let trimmed = strip_win32_prefix(interface_path.trim());
    if trimmed.is_empty() || trimmed.starts_with(r"\\") {
        return None;
    }

    // Quitar solo el GUID final de clase de interfaz `#{...}`.
    let without_class_guid = if let Some(idx) = trimmed.rfind("#{") {
        &trimmed[..idx]
    } else {
        trimmed
    };

    let instance = without_class_guid.replace('#', "\\").to_ascii_uppercase();
    if instance.is_empty() || !instance.contains('\\') {
        return None;
    }
    Some(instance)
}

/// Indica si un `deviceInstancePath` pertenece a un Sony DualSense (`0x0CE6`) o Edge (`0x0DF2`)
/// tanto por USB (`VID_054C&PID_0CE6`) como por Bluetooth (`VID&02054C_PID&0CE6`).
pub fn is_dualsense_instance_path(path: &str) -> bool {
    let u = path.to_ascii_uppercase();
    let has_vid = u.contains("VID_054C") || u.contains("VID&02054C") || u.contains("VID&00054C");
    let has_pid = u.contains("PID_0CE6")
        || u.contains("PID&0CE6")
        || u.contains("PID_0DF2")
        || u.contains("PID&0DF2");
    has_vid && has_pid
}

/// Extrae recursivamente todos los `deviceInstancePath` del JSON emitido por
/// `HidHideCLI.exe --dev-gaming`.
pub fn parse_dev_gaming_json(raw: &str) -> Vec<DevGamingDevice> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_dev_gaming(&value, &mut out);
    out
}

fn collect_dev_gaming(value: &Value, out: &mut Vec<DevGamingDevice>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_dev_gaming(item, out);
            }
        }
        Value::Object(map) => {
            let parent_name = map
                .get("friendlyName")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if let Some(dip) = map.get("deviceInstancePath").and_then(Value::as_str) {
                let dip = dip.trim();
                if !dip.is_empty() {
                    let present = map.get("present").and_then(Value::as_bool).unwrap_or(true);
                    if !out
                        .iter()
                        .any(|d| d.device_instance_path.eq_ignore_ascii_case(dip))
                    {
                        out.push(DevGamingDevice {
                            device_instance_path: dip.to_string(),
                            friendly_name: parent_name.clone(),
                            present,
                        });
                    }
                }
            }
            for v in map.values() {
                if v.is_array() || v.is_object() {
                    collect_dev_gaming(v, out);
                }
            }
        }
        _ => {}
    }
}

/// Parsea líneas de salida de `HidHideCLI.exe --dev-list` (soporta líneas entrecomilladas,
/// con prefijo `--dev-hide`, o JSON).
pub fn parse_dev_list_output(raw: &str) -> Vec<String> {
    let mut paths = BTreeSet::new();
    for line in raw.lines() {
        let mut s = line.trim();
        if s.is_empty() {
            continue;
        }
        if let Some(rest) = s.strip_prefix("--dev-hide") {
            s = rest.trim();
        }
        s = s.trim_matches('"').trim_matches('\'').trim();
        let upper = s.to_ascii_uppercase();
        if (upper.starts_with(r"HID\") || upper.starts_with(r"USB\") || upper.starts_with(r"BTH"))
            && s.contains('\\')
        {
            paths.insert(s.to_string());
        }
    }
    paths.into_iter().collect()
}

fn current_exe_path_clean() -> Result<String, HidHideError> {
    let exe = std::env::current_exe().map_err(|e| HidHideError::CurrentExe(e.to_string()))?;
    let s = exe.to_string_lossy();
    Ok(strip_win32_prefix(&s).to_string())
}

fn is_access_denied_text(msg: &str) -> bool {
    let l = msg.to_ascii_lowercase();
    l.contains("access denied")
        || l.contains("access is denied")
        || l.contains("acceso denegado")
        || l.contains("elevation")
        || l.contains("administrator")
        || l.contains("administrador")
        || l.contains("error 5")
        || l.contains("0x80070005")
        || l.contains("permission")
}

pub(crate) fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Codifica un script PowerShell en UTF-16LE Base64 para `-EncodedCommand` (sin dependencias extra).
pub(crate) fn encode_utf16le_base64(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn run_cli_raw(cli: &Path, args: &[String]) -> Result<String, HidHideError> {
    let output = Command::new(cli)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            if out.status.success() {
                Ok(stdout)
            } else {
                let combined = format!("{stdout}\n{stderr}");
                if out.status.code() == Some(5) || is_access_denied_text(&combined) {
                    Err(HidHideError::ElevationRequired)
                } else {
                    let detail = combined.trim();
                    Err(HidHideError::CommandFailed(if detail.is_empty() {
                        format!("código de salida {:?}", out.status.code())
                    } else {
                        detail.to_string()
                    }))
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            Err(HidHideError::ElevationRequired)
        }
        Err(e) => Err(HidHideError::CommandFailed(e.to_string())),
    }
}

/// Ejecuta un lote de invocaciones de `HidHideCLI.exe` en un único prompt UAC elevado.
fn run_cli_batch_elevated(cli: &Path, commands: &[Vec<String>]) -> Result<(), HidHideError> {
    if commands.is_empty() {
        return Ok(());
    }
    let cli_q = ps_single_quote(&cli.to_string_lossy());
    let mut inner_script = String::from("$ErrorActionPreference='Stop'; ");
    for args in commands {
        inner_script.push_str("& ");
        inner_script.push_str(&cli_q);
        for arg in args {
            inner_script.push(' ');
            inner_script.push_str(&ps_single_quote(arg));
        }
        inner_script.push_str("; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }; ");
    }
    let encoded_inner = encode_utf16le_base64(&inner_script);
    let launcher = format!(
        "$p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand','{encoded_inner}'; if ($null -eq $p) {{ exit 1 }}; exit $p.ExitCode"
    );
    let encoded_launcher = encode_utf16le_base64(&launcher);

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded_launcher])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| HidHideError::CommandFailed(e.to_string()))?;

    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if is_access_denied_text(&stderr) || out.status.code() == Some(1223) {
            Err(HidHideError::ElevationRequired)
        } else {
            Err(HidHideError::CommandFailed(format!(
                "HidHide elevado falló ({:?}): {}",
                out.status.code(),
                stderr.trim()
            )))
        }
    }
}

/// Ejecuta una secuencia de comandos `HidHideCLI.exe`, intentando primero sin elevación
/// y, si hace falta y `allow_elevation` es `true`, con un único prompt UAC.
fn run_cli_batch(
    cli: &Path,
    commands: &[Vec<String>],
    allow_elevation: bool,
) -> Result<(), HidHideError> {
    for (idx, args) in commands.iter().enumerate() {
        match run_cli_raw(cli, args) {
            Ok(_) => {}
            Err(HidHideError::ElevationRequired) if allow_elevation => {
                // Ejecutar los comandos restantes (o desde el actual) en una sola elevación.
                return run_cli_batch_elevated(cli, &commands[idx..]);
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn save_lock(state: &LockState) -> Result<(), std::io::Error> {
    let dir = appdata_dir();
    fs::create_dir_all(&dir)?;
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(lock_file_path(), json)
}

fn load_lock() -> Option<LockState> {
    let data = fs::read_to_string(lock_file_path()).ok()?;
    serde_json::from_str::<LockState>(&data).ok()
}

fn remove_lock() {
    let path = lock_file_path();
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

/// Gestor seguro de reglas de HidHide. Compartido vía `Arc<HidHideManager>`.
pub struct HidHideManager {
    inner: Mutex<HidHideInner>,
}

impl HidHideManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HidHideInner::default()),
        }
    }

    pub fn status(&self) -> HidHideStatus {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        HidHideStatus {
            available: find_hidhide_cli().is_some(),
            cloaking_active: g.cloaking_active,
            hidden_paths: g.hidden_paths.iter().cloned().collect(),
            whitelisted_exe: g.whitelisted_exe.clone(),
            dirty_session_recovered: g.dirty_session_recovered,
            dirty_session_pending: g.dirty_session_pending,
            warning: g.warning.clone(),
            last_error: g.last_error.clone(),
        }
    }

    /// Resuelve los `deviceInstancePath` PnP de DualSense via `HidHideCLI --dev-gaming`,
    /// emparejando con el `interface_path` de `hidapi` cuando está disponible.
    fn resolve_dualsense_paths(
        &self,
        cli: &Path,
        interface_path: Option<&str>,
    ) -> Result<Vec<String>, HidHideError> {
        let converted = interface_path.and_then(interface_path_to_instance_path);
        let gaming_devices = run_cli_raw(cli, &["--dev-gaming".to_string()])
            .map(|raw| parse_dev_gaming_json(&raw))
            .unwrap_or_default();

        let mut matched: BTreeSet<String> = BTreeSet::new();

        if let Some(ref target) = converted {
            let target_upper = target.to_ascii_uppercase();
            for dev in &gaming_devices {
                let d_upper = dev.device_instance_path.to_ascii_uppercase();
                if d_upper == target_upper
                    || (is_dualsense_instance_path(&d_upper)
                        && target_upper.starts_with(&d_upper))
                {
                    matched.insert(dev.device_instance_path.clone());
                }
            }
            if matched.is_empty() {
                matched.insert(target.clone());
            }
        } else {
            for dev in &gaming_devices {
                if dev.present && is_dualsense_instance_path(&dev.device_instance_path) {
                    matched.insert(dev.device_instance_path.clone());
                }
            }
        }

        if matched.is_empty() {
            return Err(HidHideError::DeviceInstanceNotFound);
        }
        Ok(matched.into_iter().collect())
    }

    /// Añade `sticky.exe` a la whitelist de HidHide.
    pub fn whitelist_self(&self, allow_elevation: bool) -> Result<String, HidHideError> {
        let cli = find_hidhide_cli().ok_or(HidHideError::CliNotFound)?;
        let exe = current_exe_path_clean()?;
        let cmds = vec![vec!["--app-reg".to_string(), exe.clone()]];
        run_cli_batch(&cli, &cmds, allow_elevation)?;
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.whitelisted_exe = Some(exe.clone());
        g.last_error = None;
        Ok(exe)
    }

    /// Registra whitelist, oculta el DualSense físico usando su `deviceInstancePath` y activa `--cloak-on`.
    pub fn hide_dualsense(
        &self,
        interface_path: Option<&str>,
        allow_elevation: bool,
    ) -> Result<HidHideStatus, HidHideError> {
        let Some(cli) = find_hidhide_cli() else {
            let err = HidHideError::CliNotFound;
            self.record_error(&err);
            return Err(err);
        };
        let exe = current_exe_path_clean()?;
        let paths = self.resolve_dualsense_paths(&cli, interface_path)?;

        // Guardar archivo de bloqueo ANTES de activar el ocultamiento para recuperación segura.
        let mut lock_paths: BTreeSet<String> = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.hidden_paths.clone()
        };
        for p in &paths {
            lock_paths.insert(p.clone());
        }
        let _ = save_lock(&LockState {
            hidden_paths: lock_paths.iter().cloned().collect(),
            exe_path: Some(exe.clone()),
        });

        // Pitfall #8: Siempre whitelistear sticky.exe ANTES de activar el cloak.
        let mut cmds: Vec<Vec<String>> = Vec::with_capacity(paths.len() + 2);
        cmds.push(vec!["--app-reg".to_string(), exe.clone()]);
        for p in &paths {
            cmds.push(vec!["--dev-hide".to_string(), p.clone()]);
        }
        cmds.push(vec!["--cloak-on".to_string()]);

        if let Err(err) = run_cli_batch(&cli, &cmds, allow_elevation) {
            remove_lock();
            self.record_error(&err);
            return Err(err);
        }

        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.whitelisted_exe = Some(exe);
            for p in paths {
                g.hidden_paths.insert(p);
            }
            g.cloaking_active = true;
            g.dirty_session_pending = false;
            g.warning = Some(ALREADY_OPEN_WARNING.to_string());
            g.last_error = None;
        }
        info!("HidHide cloaking activado para DualSense");
        Ok(self.status())
    }

    /// Desactiva el ocultamiento y remueve las reglas registradas por Sticky.
    pub fn unhide_managed(&self, allow_elevation: bool) -> Result<HidHideStatus, HidHideError> {
        let Some(cli) = find_hidhide_cli() else {
            remove_lock();
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.cloaking_active = false;
            g.hidden_paths.clear();
            g.dirty_session_pending = false;
            g.warning = None;
            return Ok(self.status());
        };

        let mut paths = BTreeSet::new();
        {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for p in &g.hidden_paths {
                paths.insert(p.clone());
            }
        }
        if let Some(lock) = load_lock() {
            for p in lock.hidden_paths {
                paths.insert(p);
            }
        }

        let mut cmds: Vec<Vec<String>> = Vec::with_capacity(paths.len() + 1);
        cmds.push(vec!["--cloak-off".to_string()]);
        for p in &paths {
            cmds.push(vec!["--dev-unhide".to_string(), p.clone()]);
        }

        if let Err(err) = run_cli_batch(&cli, &cmds, allow_elevation) {
            self.record_error(&err);
            return Err(err);
        }

        remove_lock();
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.cloaking_active = false;
            g.hidden_paths.clear();
            g.dirty_session_pending = false;
            g.warning = None;
            g.last_error = None;
        }
        info!("HidHide cloaking desactivado y reglas restauradas");
        Ok(self.status())
    }

    /// Botón de emergencia: apaga `--cloak-off` y limpia todas las rutas ocultas de DualSense
    /// y las gestionadas por Sticky.
    pub fn emergency_unhide_all(&self) -> Result<HidHideStatus, HidHideError> {
        let Some(cli) = find_hidhide_cli() else {
            remove_lock();
            return Err(HidHideError::CliNotFound);
        };

        let mut paths = BTreeSet::new();
        {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for p in &g.hidden_paths {
                paths.insert(p.clone());
            }
        }
        if let Some(lock) = load_lock() {
            for p in lock.hidden_paths {
                paths.insert(p);
            }
        }
        if let Ok(raw) = run_cli_raw(&cli, &["--dev-list".to_string()]) {
            for p in parse_dev_list_output(&raw) {
                paths.insert(p);
            }
        }
        if let Ok(raw) = run_cli_raw(&cli, &["--dev-gaming".to_string()]) {
            for dev in parse_dev_gaming_json(&raw) {
                if is_dualsense_instance_path(&dev.device_instance_path) {
                    paths.insert(dev.device_instance_path);
                }
            }
        }

        let mut cmds: Vec<Vec<String>> = Vec::with_capacity(paths.len() + 1);
        cmds.push(vec!["--cloak-off".to_string()]);
        for p in &paths {
            cmds.push(vec!["--dev-unhide".to_string(), p.clone()]);
        }

        if let Err(err) = run_cli_batch(&cli, &cmds, true) {
            self.record_error(&err);
            return Err(err);
        }

        remove_lock();
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.cloaking_active = false;
            g.hidden_paths.clear();
            g.dirty_session_recovered = true;
            g.dirty_session_pending = false;
            g.warning = None;
            g.last_error = None;
        }
        info!("Desocultamiento de emergencia de HidHide completado");
        Ok(self.status())
    }

    /// Comprueba al iniciar si quedó `hidhide_active.lock` de una sesión anterior sucia
    /// e intenta restaurar el mando automáticamente sin bloquear con UAC.
    pub fn recover_dirty_session_on_startup(&self) {
        if !lock_file_path().exists() {
            return;
        }
        warn!("Detectada sesión previa sucia de HidHide (hidhide_active.lock); intentando restaurar...");
        match self.unhide_managed(false) {
            Ok(_) => {
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.dirty_session_recovered = true;
                g.dirty_session_pending = false;
                info!("Sesión previa de HidHide restaurada automáticamente");
            }
            Err(e) => {
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.dirty_session_pending = true;
                g.last_error = Some(e.to_string());
                warn!("No se pudo restaurar HidHide automáticamente al iniciar: {e}");
            }
        }
    }

    /// Limpieza no interactiva al salir o entrar en pánico.
    pub fn unhide_on_exit_or_panic(&self) {
        let should_cleanup = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.cloaking_active || !g.hidden_paths.is_empty() || lock_file_path().exists()
        };
        if !should_cleanup {
            return;
        }
        if let Err(e) = self.unhide_managed(false) {
            error!("No se pudo desocultar HidHide en salida/pánico: {e}");
        }
    }

    /// Limpieza al cerrar la aplicación normalmente: intenta sin elevación primero y,
    /// si HidHide exige permisos de Administrador, eleva vía UAC para no dejar el mando oculto.
    pub fn unhide_on_normal_exit(&self) {
        let should_cleanup = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.cloaking_active || !g.hidden_paths.is_empty() || lock_file_path().exists()
        };
        if !should_cleanup {
            return;
        }
        if let Err(e) = self.unhide_managed(true) {
            error!("No se pudo desocultar HidHide al cerrar Sticky: {e}");
        }
    }

    fn record_error(&self, err: &HidHideError) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.last_error = Some(err.to_string());
    }
}

impl Default for HidHideManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Instala un `std::panic::set_hook` que intenta desocultar HidHide antes de abortar.
pub fn install_panic_hook(manager: &Arc<HidHideManager>) {
    let _ = PANIC_MANAGER.set(Arc::downgrade(manager));
    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(weak) = PANIC_MANAGER.get() {
                if let Some(mgr) = weak.upgrade() {
                    mgr.unhide_on_exit_or_panic();
                }
            }
            prev(info);
        }));
    });
}

/// Guard RAII para garantizar desocultamiento de HidHide al liberar el estado de la app.
pub struct HidHideGuard(pub Arc<HidHideManager>);

impl Drop for HidHideGuard {
    fn drop(&mut self) {
        self.0.unhide_on_exit_or_panic();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_usb_interface_path_to_instance_path() {
        let raw = r"\\?\hid#vid_054c&pid_0ce6&mi_03#7&12345678&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(
            interface_path_to_instance_path(raw).as_deref(),
            Some(r"HID\VID_054C&PID_0CE6&MI_03\7&12345678&0&0000")
        );
    }

    #[test]
    fn converts_bt_interface_path_preserving_service_guid() {
        let raw = r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_dev_vid&02054c_pid&0ce6#8&1a2b&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(
            interface_path_to_instance_path(raw).as_deref(),
            Some(r"HID\{00001124-0000-1000-8000-00805F9B34FB}_DEV_VID&02054C_PID&0CE6\8&1A2B&0&0000")
        );
    }

    #[test]
    fn converts_dualsense_edge_path_and_matches_vid_pid() {
        let raw = r"\\?\hid#vid_054c&pid_0df2&mi_03#7&deadbeef&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let inst = interface_path_to_instance_path(raw).unwrap();
        assert!(is_dualsense_instance_path(&inst));
        assert!(is_dualsense_instance_path(
            r"HID\{00001124-0000-1000-8000-00805F9B34FB}_DEV_VID&02054C_PID&0CE6\8&1&0&0000"
        ));
        assert!(!is_dualsense_instance_path(
            r"HID\VID_045E&PID_028E\6&1234&0&0000"
        ));
    }

    #[test]
    fn rejects_invalid_interface_paths() {
        assert!(interface_path_to_instance_path("").is_none());
        assert!(interface_path_to_instance_path("just-a-string").is_none());
    }

    #[test]
    fn parses_nested_dev_gaming_json() {
        let sample = r#"[
          {
            "friendlyName": "DualSense Wireless Controller",
            "devices": [
              {
                "deviceInstancePath": "HID\\VID_054C&PID_0CE6&MI_03\\7&ABC&0&0000",
                "present": true
              },
              {
                "deviceInstancePath": "USB\\VID_054C&PID_0CE6\\6&111&0&2",
                "present": false
              }
            ]
          }
        ]"#;
        let devs = parse_dev_gaming_json(sample);
        assert_eq!(devs.len(), 2);
        assert!(devs[0].present);
        assert!(!devs[1].present);
        assert!(is_dualsense_instance_path(&devs[0].device_instance_path));
    }

    #[test]
    fn parses_dev_list_lines() {
        let raw = "--dev-hide \"HID\\VID_054C&PID_0CE6&MI_03\\7&ABC&0&0000\"\r\nHID\\{00001124-0000-1000-8000-00805F9B34FB}_DEV_VID&02054C_PID&0CE6\\8&1&0&0000\r\nignored\r\n";
        let list = parse_dev_list_output(raw);
        assert_eq!(list.len(), 2);
    }
}

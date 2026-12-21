//! Detección de los drivers ViGEmBus e HidHide (Fase 3).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_HANDLE,
    SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
};

pub const VIGEMBUS_RELEASE_URL: &str = "https://github.com/nefarius/ViGEmBus/releases";
pub const HIDHIDE_RELEASE_URL: &str = "https://github.com/nefarius/HidHide/releases";
pub const DEFAULT_HIDHIDE_CLI: &str =
    r"C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe";

/// Estado detectado de los drivers requeridos/recomendados.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DriverStatus {
    pub vigembus_installed: bool,
    pub vigembus_running: bool,
    pub vigembus_url: String,
    pub hidhide_installed: bool,
    pub hidhide_running: bool,
    pub hidhide_cli_path: Option<String>,
    pub hidhide_url: String,
}

/// Guard RAII para cerrar handles del Service Control Manager.
struct ScHandle(SC_HANDLE);

impl Drop for ScHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
}

/// Consulta si un servicio de Windows existe (`installed`) y está ejecutándose (`running`).
fn query_service(name: &str) -> (bool, bool) {
    let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let Ok(scm_raw) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return (false, false);
        };
        let scm = ScHandle(scm_raw);
        let Ok(svc_raw) = OpenServiceW(scm.0, PCWSTR(wide_name.as_ptr()), SERVICE_QUERY_STATUS)
        else {
            return (false, false);
        };
        let svc = ScHandle(svc_raw);
        let mut status = SERVICE_STATUS::default();
        if QueryServiceStatus(svc.0, &mut status).is_ok() {
            (true, status.dwCurrentState == SERVICE_RUNNING)
        } else {
            (true, false)
        }
    }
}

/// Localiza `HidHideCLI.exe` en las rutas estándar de instalación.
pub fn find_hidhide_cli() -> Option<PathBuf> {
    let default = PathBuf::from(DEFAULT_HIDHIDE_CLI);
    if default.is_file() {
        return Some(default);
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        let candidate = PathBuf::from(program_files)
            .join("Nefarius Software Solutions")
            .join("HidHide")
            .join("x64")
            .join("HidHideCLI.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Detecta el estado actual de ViGEmBus e HidHide.
///
/// Nota: No llamar desde el hot loop del Engine.
pub fn detect_drivers() -> DriverStatus {
    let (mut vigembus_installed, mut vigembus_running) = query_service("ViGEmBus");
    if !vigembus_running {
        // Fallback: comprobar si podemos abrir directamente el bus ViGEmBus.
        if vigem_rust::Client::connect().is_ok() {
            vigembus_installed = true;
            vigembus_running = true;
        }
    }

    let (hidhide_svc_installed, hidhide_running) = query_service("HidHide");
    let hidhide_cli = find_hidhide_cli();
    let hidhide_installed = hidhide_svc_installed || hidhide_cli.is_some();

    DriverStatus {
        vigembus_installed,
        vigembus_running,
        vigembus_url: VIGEMBUS_RELEASE_URL.to_string(),
        hidhide_installed,
        hidhide_running,
        hidhide_cli_path: hidhide_cli.map(|p| p.to_string_lossy().into_owned()),
        hidhide_url: HIDHIDE_RELEASE_URL.to_string(),
    }
}

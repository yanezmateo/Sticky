//! Hilo Watcher de ventana/proceso en primer plano cada 500 ms (Sección 8).
//!
//! - Consulta `GetForegroundWindow` -> `GetWindowThreadProcessId` -> `OpenProcess` ->
//!   `QueryFullProcessImageNameW` -> basename en minúsculas.
//! - Si coincide con `linked_exes` de algún perfil y `auto_switch_enabled` está activo,
//!   compila el nuevo `RuntimeConfig` fuera del hot loop y lo publica vía `ArcSwap`.
//! - Ignora la propia ventana (`sticky.exe`) y fallos de lectura (ej. UAC / procesos elevados).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use arc_swap::ArcSwap;
use crossbeam_channel::{bounded, Receiver, Sender};
use tauri::{AppHandle, Emitter};
use tracing::info;
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::engine::EngineCmd;
use crate::profiles::schema::{compile_runtime_config, Profile, RuntimeConfig};
use crate::profiles::store::{normalize_exe_name, ProfileStore};

const WATCHER_INTERVAL: Duration = Duration::from_millis(500);

/// Obtiene el basename en minúsculas del `.exe` de la ventana actualmente en primer plano.
pub fn get_foreground_exe_name() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }

        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || size == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        normalize_exe_name(&full_path)
    }
}

/// Nombre del ejecutable propio (`sticky.exe`), usado para no revertir perfil al enfocar la app.
pub fn current_exe_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .and_then(|n| normalize_exe_name(&n))
        .unwrap_or_else(|| "sticky.exe".to_string())
}

/// Lógica pura de decisión para el cambio automático de perfil por `.exe`.
///
/// Devuelve `Some(target_profile_id)` solo si corresponde cambiar de perfil.
pub fn resolve_auto_switch_target(
    detected_exe: Option<&str>,
    self_exe: &str,
    auto_switch_enabled: bool,
    current_profile_id: &str,
    profiles: &[Profile],
) -> Option<String> {
    if !auto_switch_enabled || profiles.is_empty() {
        return None;
    }

    let exe = normalize_exe_name(detected_exe?)?;
    if let Some(own) = normalize_exe_name(self_exe) {
        if exe == own {
            return None;
        }
    }

    let matched = profiles.iter().find(|p| {
        p.linked_exes
            .iter()
            .any(|entry| normalize_exe_name(entry).as_deref() == Some(exe.as_str()))
    });

    let target = if let Some(m) = matched {
        m
    } else {
        // Si el usuario eligió manualmente un perfil general sin linked_exes,
        // no sobreescribirlo al cambiar a una app no vinculada (ej. Chrome/Notepad).
        let current = profiles.iter().find(|p| p.id == current_profile_id);
        if let Some(cur) = current {
            if cur.linked_exes.is_empty() {
                return None;
            }
        }
        profiles
            .iter()
            .find(|p| p.is_default)
            .unwrap_or(&profiles[0])
    };

    if target.id == current_profile_id {
        None
    } else {
        Some(target.id.clone())
    }
}

/// Handle del hilo Watcher para detenerlo limpiamente al cerrar la aplicación.
pub struct WatcherHandle {
    stop_tx: Sender<()>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl WatcherHandle {
    pub fn spawn(
        store: Arc<Mutex<ProfileStore>>,
        active_profile_id: Arc<Mutex<String>>,
        runtime_config: Arc<ArcSwap<RuntimeConfig>>,
        revision: Arc<AtomicU64>,
        engine_cmd_tx: Sender<EngineCmd>,
        app_handle: Option<AppHandle>,
    ) -> Self {
        let (stop_tx, stop_rx) = bounded::<()>(1);
        let self_exe = current_exe_name();

        let thread = thread::Builder::new()
            .name("sticky-watcher".to_string())
            .spawn(move || {
                watcher_loop(
                    stop_rx,
                    self_exe,
                    store,
                    active_profile_id,
                    runtime_config,
                    revision,
                    engine_cmd_tx,
                    app_handle,
                );
            })
            .expect("failed to spawn Sticky watcher thread");

        Self {
            stop_tx,
            thread: Mutex::new(Some(thread)),
        }
    }

    pub fn shutdown(&self) {
        let _ = self.stop_tx.try_send(());
        if let Some(h) = self
            .thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = h.join();
        }
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[allow(clippy::too_many_arguments)]
fn watcher_loop(
    stop_rx: Receiver<()>,
    self_exe: String,
    store: Arc<Mutex<ProfileStore>>,
    active_profile_id: Arc<Mutex<String>>,
    runtime_config: Arc<ArcSwap<RuntimeConfig>>,
    revision: Arc<AtomicU64>,
    engine_cmd_tx: Sender<EngineCmd>,
    app_handle: Option<AppHandle>,
) {
    info!("Hilo Watcher de Sticky iniciado (intervalo 500 ms)");

    loop {
        if stop_rx.recv_timeout(WATCHER_INTERVAL).is_ok() {
            break;
        }

        let detected = get_foreground_exe_name();
        let current_id = active_profile_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        let switched_profile = {
            let store_guard = store.lock().unwrap_or_else(|e| e.into_inner());
            let target_id = resolve_auto_switch_target(
                detected.as_deref(),
                &self_exe,
                store_guard.settings().auto_switch_enabled,
                &current_id,
                store_guard.profiles(),
            );
            target_id.and_then(|id| store_guard.find_by_id(&id).cloned())
        };

        if let Some(profile) = switched_profile {
            let rev = revision.fetch_add(1, Ordering::Relaxed) + 1;
            let compiled = compile_runtime_config(&profile, rev);
            runtime_config.store(Arc::new(compiled));
            *active_profile_id
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = profile.id.clone();
            let _ = engine_cmd_tx.try_send(EngineCmd::ForceOutputRefresh);

            info!(
                "Auto-switch de perfil: '{}' (proceso activo: {:?})",
                profile.name, detected
            );

            if let Some(ref handle) = app_handle {
                let _ = handle.emit("profile-switched", profile.id.clone());
            }
        }
    }

    info!("Hilo Watcher de Sticky detenido limpiamente");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profiles() -> Vec<Profile> {
        let mut def = Profile::default();
        def.id = "default".to_string();
        def.is_default = true;

        let mut apex = Profile::default();
        apex.id = "apex".to_string();
        apex.is_default = false;
        apex.linked_exes = vec!["R5Apex.EXE".to_string(), "cs2.exe".to_string()];

        vec![def, apex]
    }

    #[test]
    fn switches_to_linked_exe_case_insensitive() {
        let profiles = sample_profiles();
        let next = resolve_auto_switch_target(
            Some("r5apex.exe"),
            "sticky.exe",
            true,
            "default",
            &profiles,
        );
        assert_eq!(next.as_deref(), Some("apex"));
    }

    #[test]
    fn reverts_to_default_for_unlinked_exe() {
        let profiles = sample_profiles();
        let next = resolve_auto_switch_target(
            Some("notepad.exe"),
            "sticky.exe",
            true,
            "apex",
            &profiles,
        );
        assert_eq!(next.as_deref(), Some("default"));
    }

    #[test]
    fn ignores_self_exe_and_none_and_disabled_auto_switch() {
        let profiles = sample_profiles();

        assert_eq!(
            resolve_auto_switch_target(
                Some("Sticky.exe"),
                "sticky.exe",
                true,
                "apex",
                &profiles,
            ),
            None
        );

        assert_eq!(
            resolve_auto_switch_target(None, "sticky.exe", true, "apex", &profiles),
            None
        );

        assert_eq!(
            resolve_auto_switch_target(
                Some("r5apex.exe"),
                "sticky.exe",
                false,
                "default",
                &profiles,
            ),
            None
        );
    }

    #[test]
    fn returns_none_when_target_is_already_active() {
        let profiles = sample_profiles();
        assert_eq!(
            resolve_auto_switch_target(
                Some("cs2.exe"),
                "sticky.exe",
                true,
                "apex",
                &profiles,
            ),
            None
        );
        assert_eq!(
            resolve_auto_switch_target(
                Some("chrome.exe"),
                "sticky.exe",
                true,
                "default",
                &profiles,
            ),
            None
        );
    }

    #[test]
    fn keeps_manual_unlinked_profile_on_unlinked_exe() {
        let mut profiles = sample_profiles();
        let mut manual = Profile::default();
        manual.id = "fps-manual".to_string();
        manual.is_default = false;
        manual.linked_exes = Vec::new();
        profiles.push(manual);

        assert_eq!(
            resolve_auto_switch_target(
                Some("notepad.exe"),
                "sticky.exe",
                true,
                "fps-manual",
                &profiles,
            ),
            None
        );
        // Pero si se abre un juego vinculado, sí debe cambiar automáticamente.
        assert_eq!(
            resolve_auto_switch_target(
                Some("r5apex.exe"),
                "sticky.exe",
                true,
                "fps-manual",
                &profiles,
            )
            .as_deref(),
            Some("apex")
        );
    }
}

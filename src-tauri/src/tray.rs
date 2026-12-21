//! System Tray (Fase 6): icono, menú, cierre a segundo plano y notificación nativa.
//!
//! Menú: *Abrir Sticky*, *Activar/Pausar corrección*, *Cambiar perfil*,
//! *Desocultar mandos* y *Salir*. Toda la lógica corre fuera del hot loop del Engine.

use std::sync::atomic::Ordering;

use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Listener, Manager, Window};
use tauri_plugin_notification::NotificationExt;

use crate::commands::{emergency_unhide_inner, select_profile_inner, AppState};
use crate::engine::EngineCmd;
use crate::profiles::schema::TrayNotificationMode;

pub const TRAY_ID: &str = "sticky-tray";
const PROFILE_PREFIX: &str = "profile:";

/// Textos del menú / notificación (ES por defecto, EN si `language == "en"`).
fn tr(lang: &str, key: &str) -> &'static str {
    let en = lang == "en";
    match key {
        "open" => if en { "Open Sticky" } else { "Abrir Sticky" },
        "pause" => if en { "Pause correction" } else { "Pausar corrección" },
        "resume" => if en { "Enable correction" } else { "Activar corrección" },
        "profile" => if en { "Switch profile" } else { "Cambiar perfil" },
        "unhide" => if en { "Unhide controllers" } else { "Desocultar mandos" },
        "quit" => if en { "Quit" } else { "Salir" },
        "notify" => if en {
            "Sticky is still running in the background in the system tray. Click the icon to open it or quit."
        } else {
            "Sticky sigue ejecutándose en segundo plano en la bandeja del sistema. Haz clic en el icono para abrirlo o salir."
        },
        _ => "",
    }
}

/// Decide si se muestra la notificación al ocultar a la bandeja.
pub fn should_notify(mode: TrayNotificationMode, already_shown: bool) -> bool {
    match mode {
        TrayNotificationMode::Always => true,
        TrayNotificationMode::FirstTimeOnly => !already_shown,
        TrayNotificationMode::Never => false,
    }
}

/// Muestra, restaura y enfoca la ventana principal; reanuda la telemetría a 60 Hz.
pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        app.state::<AppState>().engine.set_window_visible(true);
    }
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<AppState>();
    let (lang, profiles) = {
        let store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        let profiles: Vec<(String, String)> = store
            .profiles()
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        (store.settings().language.clone(), profiles)
    };
    let active_id = state
        .active_profile_id
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let enabled = state.correction_enabled.load(Ordering::Relaxed);

    let open = MenuItemBuilder::with_id("open", tr(&lang, "open")).build(app)?;
    let toggle = MenuItemBuilder::with_id(
        "toggle",
        tr(&lang, if enabled { "pause" } else { "resume" }),
    )
    .build(app)?;
    let mut sub = SubmenuBuilder::new(app, tr(&lang, "profile"));
    for (id, name) in &profiles {
        let item = CheckMenuItemBuilder::with_id(format!("{PROFILE_PREFIX}{id}"), name)
            .checked(*id == active_id)
            .build(app)?;
        sub = sub.item(&item);
    }
    let sub = sub.build()?;
    let unhide = MenuItemBuilder::with_id("unhide", tr(&lang, "unhide")).build(app)?;
    let quit = MenuItemBuilder::with_id("quit", tr(&lang, "quit")).build(app)?;

    MenuBuilder::new(app)
        .item(&open)
        .separator()
        .item(&toggle)
        .item(&sub)
        .item(&unhide)
        .separator()
        .item(&quit)
        .build()
}

/// Reconstruye el menú (perfiles, idioma, estado de corrección).
pub fn refresh_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        match build_menu(app) {
            Ok(menu) => {
                let _ = tray.set_menu(Some(menu));
            }
            Err(e) => tracing::warn!("No se pudo reconstruir el menú del tray: {e}"),
        }
    }
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "open" => show_main_window(app),
        "toggle" => {
            let state = app.state::<AppState>();
            let new_val = !state.correction_enabled.load(Ordering::Relaxed);
            state.correction_enabled.store(new_val, Ordering::Relaxed);
            let _ = state.engine.send(EngineCmd::SetCorrectionEnabled(new_val));
            let _ = app.emit("correction-changed", new_val);
            refresh_menu(app);
        }
        "unhide" => {
            let state = app.state::<AppState>();
            if let Err(e) = emergency_unhide_inner(&state) {
                tracing::warn!("Desocultar mandos desde el tray falló: {e}");
            }
        }
        "quit" => {
            crate::shutdown_app(app);
            app.exit(0);
        }
        other => {
            if let Some(pid) = other.strip_prefix(PROFILE_PREFIX) {
                let state = app.state::<AppState>();
                match select_profile_inner(&state, pid) {
                    // El listener de "profile-switched" refresca el menú.
                    Ok(p) => {
                        let _ = app.emit("profile-switched", p.id);
                    }
                    Err(e) => tracing::warn!("Cambio de perfil desde el tray falló: {e}"),
                }
            }
        }
    }
}

/// Crea el icono de bandeja. Debe llamarse desde `.setup()` (con `AppState` ya gestionado).
pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Sticky")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    // Refrescar el menú cuando el Watcher o la UI cambian de perfil.
    let handle = app.clone();
    app.listen("profile-switched", move |_| refresh_menu(&handle));
    Ok(())
}

/// Intercepta el cierre de la ventana principal.
///
/// Con `minimize_to_tray_on_close`: `prevent_close()`, oculta la ventana, pausa la
/// telemetría y muestra (según ajustes) una notificación nativa. Si no, deja cerrar
/// (el handler `ExitRequested` de `lib.rs` detiene Engine y restaura HidHide).
pub fn on_close_requested(window: &Window, api: &tauri::CloseRequestApi) {
    if window.label() != "main" {
        return;
    }
    let app = window.app_handle();
    let state = app.state::<AppState>();
    state.engine.set_window_visible(false);

    let (to_tray, notify, lang) = {
        let mut store = state.store.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = store.settings().clone();
        let notify = should_notify(s.tray_notification_mode, s.tray_notification_shown);
        if s.minimize_to_tray_on_close && notify && !s.tray_notification_shown {
            s.tray_notification_shown = true;
            let _ = store.update_settings(s.clone());
        }
        (s.minimize_to_tray_on_close, notify, s.language)
    };

    if !to_tray {
        return;
    }
    api.prevent_close();
    let _ = window.hide();
    if notify {
        let _ = app
            .notification()
            .builder()
            .title("Sticky")
            .body(tr(&lang, "notify"))
            .show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_modes() {
        assert!(should_notify(TrayNotificationMode::Always, true));
        assert!(should_notify(TrayNotificationMode::FirstTimeOnly, false));
        assert!(!should_notify(TrayNotificationMode::FirstTimeOnly, true));
        assert!(!should_notify(TrayNotificationMode::Never, false));
    }

    #[test]
    fn labels_are_localized() {
        assert_eq!(tr("es", "quit"), "Salir");
        assert_eq!(tr("en", "quit"), "Quit");
        assert!(tr("es", "notify").contains("bandeja"));
    }
}

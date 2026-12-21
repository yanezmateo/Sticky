//! Inyección de teclado y mouse vía Win32 `SendInput` con scan codes (Sección 8).
//!
//! - Usa `KEYEVENTF_SCANCODE` (y `KEYEVENTF_EXTENDEDKEY` cuando corresponde) con `wVk = 0`
//!   para máxima compatibilidad con juegos DirectInput/RawInput.
//! - Todo el hot path (`KbmEventQueue`, `DirectKbmTracker`, `send_kbm_events`) es **zero-alloc**
//!   y opera sobre buffers fijos en stack.
//! - **Aislamiento UIPI de Windows:** `sticky.exe` corre como `asInvoker` para no romper
//!   el autostart; si un juego se ejecuta elevado como Administrador, Windows bloquea
//!   `SendInput` hacia esa ventana (ViGEmBus sigue funcionando normalmente).

use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, VIRTUAL_KEY,
};

use crate::profiles::schema::{CompiledBind, InputButton, MouseBtn};

/// Aviso informativo de UIPI para la pestaña Binds y Macros.
pub const UIPI_WARNING: &str = "Sticky se ejecuta sin elevación permanente (asInvoker) para mantener el inicio automático con Windows. Si un juego se ejecuta como Administrador, Windows bloqueará el envío de teclas/mouse (SendInput) hacia esa ventana, aunque el mando virtual ViGEmBus seguirá funcionando con normalidad.";

/// Capacidad fija de eventos KBM en un único tick del hot loop (cero heap).
pub const MAX_KBM_EVENTS: usize = 64;

const XBUTTON1_DATA: u32 = 0x0001;
const XBUTTON2_DATA: u32 = 0x0002;

/// Evento elemental de teclado o mouse (`Copy`, sin heap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KbmEvent {
    KeyDown { scan_code: u16, extended: bool },
    KeyUp { scan_code: u16, extended: bool },
    MouseDown(MouseBtn),
    MouseUp(MouseBtn),
}

/// Cola fija en stack para acumular eventos de teclado/mouse durante un tick.
#[derive(Debug, Clone, Copy)]
pub struct KbmEventQueue {
    buf: [KbmEvent; MAX_KBM_EVENTS],
    len: usize,
}

impl Default for KbmEventQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl KbmEventQueue {
    #[inline]
    pub const fn new() -> Self {
        Self {
            buf: [KbmEvent::MouseUp(MouseBtn::Left); MAX_KBM_EVENTS],
            len: 0,
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    pub fn push(&mut self, ev: KbmEvent) -> bool {
        if self.len >= MAX_KBM_EVENTS {
            return false;
        }
        self.buf[self.len] = ev;
        self.len += 1;
        true
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn as_slice(&self) -> &[KbmEvent] {
        &self.buf[..self.len]
    }
}

/// Destino directo de teclado o mouse para `DirectKbmTracker`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectKbmTarget {
    Key { scan_code: u16, extended: bool },
    Mouse(MouseBtn),
}

impl DirectKbmTarget {
    #[inline]
    pub const fn down_event(self) -> KbmEvent {
        match self {
            Self::Key {
                scan_code,
                extended,
            } => KbmEvent::KeyDown {
                scan_code,
                extended,
            },
            Self::Mouse(btn) => KbmEvent::MouseDown(btn),
        }
    }

    #[inline]
    pub const fn up_event(self) -> KbmEvent {
        match self {
            Self::Key {
                scan_code,
                extended,
            } => KbmEvent::KeyUp {
                scan_code,
                extended,
            },
            Self::Mouse(btn) => KbmEvent::MouseUp(btn),
        }
    }
}

/// Rastrea flancos de botones mapeados directamente a `Key` / `Mouse` (zero-alloc).
///
/// Lleva conteo por referencia entre las 23 ranuras de botones: si dos botones del mando
/// apuntan a la misma tecla, solo emite `KeyDown` cuando pasa de 0→1 y `KeyUp` de 1→0.
#[derive(Debug, Clone, Copy)]
pub struct DirectKbmTracker {
    held: [Option<DirectKbmTarget>; InputButton::COUNT],
}

impl Default for DirectKbmTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl DirectKbmTracker {
    #[inline]
    pub const fn new() -> Self {
        Self {
            held: [None; InputButton::COUNT],
        }
    }

    #[inline]
    fn count_held(&self, target: DirectKbmTarget) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < InputButton::COUNT {
            if self.held[i] == Some(target) {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Actualiza los binds directos `Key`/`Mouse` según `raw_buttons` y `binds`.
    pub fn update(
        &mut self,
        raw_buttons: u32,
        binds: &[CompiledBind; InputButton::COUNT],
        out: &mut KbmEventQueue,
    ) {
        for &btn in &InputButton::ALL {
            let idx = btn.index();
            let pressed = (raw_buttons & (1u32 << idx)) != 0;
            let desired = if pressed {
                match binds[idx] {
                    CompiledBind::Key {
                        scan_code,
                        extended,
                    } => Some(DirectKbmTarget::Key {
                        scan_code,
                        extended,
                    }),
                    CompiledBind::Mouse(mouse_btn) => Some(DirectKbmTarget::Mouse(mouse_btn)),
                    _ => None,
                }
            } else {
                None
            };

            let prev = self.held[idx];
            if prev == desired {
                continue;
            }

            if let Some(old_target) = prev {
                self.held[idx] = None;
                if self.count_held(old_target) == 0 {
                    let _ = out.push(old_target.up_event());
                }
            }

            if let Some(new_target) = desired {
                let already_down = self.count_held(new_target) > 0;
                self.held[idx] = Some(new_target);
                if !already_down {
                    let _ = out.push(new_target.down_event());
                }
            }
        }
    }

    /// Libera de forma segura todas las teclas/botones de mouse retenidos (deduplicados).
    pub fn release_all(&mut self, out: &mut KbmEventQueue) {
        let mut i = 0usize;
        while i < InputButton::COUNT {
            if let Some(target) = self.held[i].take() {
                if self.count_held(target) == 0 {
                    let _ = out.push(target.up_event());
                }
            }
            i += 1;
        }
    }
}

/// Construye la estructura Win32 `INPUT` para un evento de teclado (scan code) o mouse.
#[inline]
pub fn build_win32_input(ev: KbmEvent) -> INPUT {
    match ev {
        KbmEvent::KeyDown {
            scan_code,
            extended,
        } => {
            let mut flags = KEYEVENTF_SCANCODE;
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: scan_code,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
        KbmEvent::KeyUp {
            scan_code,
            extended,
        } => {
            let mut flags = KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP;
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: scan_code,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
        KbmEvent::MouseDown(btn) => {
            let (flags, mouse_data) = match btn {
                MouseBtn::Left => (MOUSEEVENTF_LEFTDOWN, 0),
                MouseBtn::Right => (MOUSEEVENTF_RIGHTDOWN, 0),
                MouseBtn::Middle => (MOUSEEVENTF_MIDDLEDOWN, 0),
                MouseBtn::X1 => (MOUSEEVENTF_XDOWN, XBUTTON1_DATA),
                MouseBtn::X2 => (MOUSEEVENTF_XDOWN, XBUTTON2_DATA),
            };
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: mouse_data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
        KbmEvent::MouseUp(btn) => {
            let (flags, mouse_data) = match btn {
                MouseBtn::Left => (MOUSEEVENTF_LEFTUP, 0),
                MouseBtn::Right => (MOUSEEVENTF_RIGHTUP, 0),
                MouseBtn::Middle => (MOUSEEVENTF_MIDDLEUP, 0),
                MouseBtn::X1 => (MOUSEEVENTF_XUP, XBUTTON1_DATA),
                MouseBtn::X2 => (MOUSEEVENTF_XUP, XBUTTON2_DATA),
            };
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: mouse_data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
    }
}

/// Envía un slice de eventos a Windows usando `SendInput` (cero asignaciones en heap).
/// Devuelve el número de eventos insertados exitosamente en el stream de entrada.
pub fn send_kbm_events(events: &[KbmEvent]) -> usize {
    if events.is_empty() {
        return 0;
    }

    let mut sent_total = 0usize;
    let mut native = [INPUT::default(); MAX_KBM_EVENTS];

    for chunk in events.chunks(MAX_KBM_EVENTS) {
        for (i, &ev) in chunk.iter().enumerate() {
            native[i] = build_win32_input(ev);
        }
        let inserted = unsafe {
            SendInput(
                &native[..chunk.len()],
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        sent_total += inserted as usize;
    }

    sent_total
}

// ---------------------------------------------------------------------------
// Tabla física de scan codes (IBM PC Set 1, layout físico US)
// ---------------------------------------------------------------------------

pub const SCAN_CODE_TABLE: &[(&str, u16, bool)] = &[
    // Letras
    ("A", 0x1E, false),
    ("B", 0x30, false),
    ("C", 0x2E, false),
    ("D", 0x20, false),
    ("E", 0x12, false),
    ("F", 0x21, false),
    ("G", 0x22, false),
    ("H", 0x23, false),
    ("I", 0x17, false),
    ("J", 0x24, false),
    ("K", 0x25, false),
    ("L", 0x26, false),
    ("M", 0x32, false),
    ("N", 0x31, false),
    ("O", 0x18, false),
    ("P", 0x19, false),
    ("Q", 0x10, false),
    ("R", 0x13, false),
    ("S", 0x1F, false),
    ("T", 0x14, false),
    ("U", 0x16, false),
    ("V", 0x2F, false),
    ("W", 0x11, false),
    ("X", 0x2D, false),
    ("Y", 0x15, false),
    ("Z", 0x2C, false),
    // Fila numérica
    ("1", 0x02, false),
    ("2", 0x03, false),
    ("3", 0x04, false),
    ("4", 0x05, false),
    ("5", 0x06, false),
    ("6", 0x07, false),
    ("7", 0x08, false),
    ("8", 0x09, false),
    ("9", 0x0A, false),
    ("0", 0x0B, false),
    // Teclas de función
    ("F1", 0x3B, false),
    ("F2", 0x3C, false),
    ("F3", 0x3D, false),
    ("F4", 0x3E, false),
    ("F5", 0x3F, false),
    ("F6", 0x40, false),
    ("F7", 0x41, false),
    ("F8", 0x42, false),
    ("F9", 0x43, false),
    ("F10", 0x44, false),
    ("F11", 0x57, false),
    ("F12", 0x58, false),
    // Control / modificadores
    ("Escape", 0x01, false),
    ("Tab", 0x0F, false),
    ("CapsLock", 0x3A, false),
    ("LShift", 0x2A, false),
    ("RShift", 0x36, false),
    ("LCtrl", 0x1D, false),
    ("RCtrl", 0x1D, true),
    ("LAlt", 0x38, false),
    ("RAlt", 0x38, true),
    ("Space", 0x39, false),
    ("Enter", 0x1C, false),
    ("Backspace", 0x0E, false),
    // Navegación extendida
    ("Insert", 0x52, true),
    ("Delete", 0x53, true),
    ("Home", 0x47, true),
    ("End", 0x4F, true),
    ("PageUp", 0x49, true),
    ("PageDown", 0x51, true),
    // Flechas extendidas
    ("ArrowUp", 0x48, true),
    ("ArrowDown", 0x50, true),
    ("ArrowLeft", 0x4B, true),
    ("ArrowRight", 0x4D, true),
];

/// Busca `(scan_code, extended)` por nombre lógico de tecla (case-insensitive).
pub fn lookup_scan_code(name: &str) -> Option<(u16, bool)> {
    let trimmed = name.trim();
    SCAN_CODE_TABLE
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(trimmed))
        .map(|&(_, sc, ext)| (sc, ext))
}

/// Devuelve el nombre legible de un scan code físico si está en la tabla estándar.
pub fn scan_code_name(scan_code: u16, extended: bool) -> Option<&'static str> {
    SCAN_CODE_TABLE
        .iter()
        .find(|&&(_, sc, ext)| sc == scan_code && ext == extended)
        .map(|&(name, _, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::vigem::btn_bit;

    #[test]
    fn build_win32_input_keyboard_uses_scancode_and_extended_flags() {
        let down = build_win32_input(KbmEvent::KeyDown {
            scan_code: 0x1E,
            extended: false,
        });
        assert_eq!(down.r#type, INPUT_KEYBOARD);
        unsafe {
            assert_eq!(down.Anonymous.ki.wVk, VIRTUAL_KEY(0));
            assert_eq!(down.Anonymous.ki.wScan, 0x1E);
            assert_eq!(down.Anonymous.ki.dwFlags, KEYEVENTF_SCANCODE);
        }

        let up_ext = build_win32_input(KbmEvent::KeyUp {
            scan_code: 0x48,
            extended: true,
        });
        assert_eq!(up_ext.r#type, INPUT_KEYBOARD);
        unsafe {
            assert_eq!(up_ext.Anonymous.ki.wVk, VIRTUAL_KEY(0));
            assert_eq!(up_ext.Anonymous.ki.wScan, 0x48);
            assert_eq!(
                up_ext.Anonymous.ki.dwFlags,
                KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
            );
        }
    }

    #[test]
    fn build_win32_input_mouse_flags_and_xbuttons() {
        let ldown = build_win32_input(KbmEvent::MouseDown(MouseBtn::Left));
        assert_eq!(ldown.r#type, INPUT_MOUSE);
        unsafe {
            assert_eq!(ldown.Anonymous.mi.dwFlags, MOUSEEVENTF_LEFTDOWN);
            assert_eq!(ldown.Anonymous.mi.mouseData, 0);
        }

        let rup = build_win32_input(KbmEvent::MouseUp(MouseBtn::Right));
        unsafe {
            assert_eq!(rup.Anonymous.mi.dwFlags, MOUSEEVENTF_RIGHTUP);
        }

        let mdown = build_win32_input(KbmEvent::MouseDown(MouseBtn::Middle));
        unsafe {
            assert_eq!(mdown.Anonymous.mi.dwFlags, MOUSEEVENTF_MIDDLEDOWN);
        }

        let x1 = build_win32_input(KbmEvent::MouseDown(MouseBtn::X1));
        unsafe {
            assert_eq!(x1.Anonymous.mi.dwFlags, MOUSEEVENTF_XDOWN);
            assert_eq!(x1.Anonymous.mi.mouseData, 0x0001);
        }

        let x2 = build_win32_input(KbmEvent::MouseUp(MouseBtn::X2));
        unsafe {
            assert_eq!(x2.Anonymous.mi.dwFlags, MOUSEEVENTF_XUP);
            assert_eq!(x2.Anonymous.mi.mouseData, 0x0002);
        }
    }

    #[test]
    fn direct_kbm_tracker_refcounts_shared_key_and_releases_all() {
        let mut tracker = DirectKbmTracker::new();
        let mut q = KbmEventQueue::new();
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        binds[InputButton::Cross.index()] = CompiledBind::Key {
            scan_code: 0x39,
            extended: false,
        };
        binds[InputButton::PaddleLeft.index()] = CompiledBind::Key {
            scan_code: 0x39,
            extended: false,
        };
        binds[InputButton::Square.index()] = CompiledBind::Mouse(MouseBtn::Left);

        // Pulsar Cross -> KeyDown
        tracker.update(btn_bit(InputButton::Cross), &binds, &mut q);
        assert_eq!(
            q.as_slice(),
            &[KbmEvent::KeyDown {
                scan_code: 0x39,
                extended: false,
            }]
        );

        // Pulsar PaddleLeft (misma tecla) + Square -> solo MouseDown nuevo
        q.clear();
        tracker.update(
            btn_bit(InputButton::Cross)
                | btn_bit(InputButton::PaddleLeft)
                | btn_bit(InputButton::Square),
            &binds,
            &mut q,
        );
        assert_eq!(q.as_slice(), &[KbmEvent::MouseDown(MouseBtn::Left)]);

        // Soltar Cross mientras PaddleLeft sigue pulsado -> NO debe emitir KeyUp todavía
        q.clear();
        tracker.update(
            btn_bit(InputButton::PaddleLeft) | btn_bit(InputButton::Square),
            &binds,
            &mut q,
        );
        assert!(q.is_empty());

        // release_all debe soltar Space y MouseLeft exactamente una vez cada uno
        q.clear();
        tracker.release_all(&mut q);
        assert_eq!(q.len(), 2);
        assert!(q.as_slice().contains(&KbmEvent::KeyUp {
            scan_code: 0x39,
            extended: false,
        }));
        assert!(q.as_slice().contains(&KbmEvent::MouseUp(MouseBtn::Left)));

        // Llamada repetida a release_all es idempotente
        q.clear();
        tracker.release_all(&mut q);
        assert!(q.is_empty());
    }

    #[test]
    fn scan_code_table_roundtrip_and_extended_keys() {
        assert_eq!(lookup_scan_code("a"), Some((0x1E, false)));
        assert_eq!(lookup_scan_code("SPACE"), Some((0x39, false)));
        assert_eq!(lookup_scan_code("RCtrl"), Some((0x1D, true)));
        assert_eq!(lookup_scan_code("LCtrl"), Some((0x1D, false)));
        assert_eq!(lookup_scan_code("ArrowUp"), Some((0x48, true)));
        assert_eq!(lookup_scan_code("PageDown"), Some((0x51, true)));
        assert_eq!(lookup_scan_code("NonExistent"), None);

        assert_eq!(scan_code_name(0x1E, false), Some("A"));
        assert_eq!(scan_code_name(0x1D, true), Some("RCtrl"));
        assert_eq!(scan_code_name(0x1D, false), Some("LCtrl"));
        assert_eq!(scan_code_name(0x48, true), Some("ArrowUp"));
    }
}

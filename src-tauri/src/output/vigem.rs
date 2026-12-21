//! Wrapper `vigem-rust` para salida virtual Xbox 360 y DualShock 4 (Fase 3).
//!
//! - Soporta cambio dinámico entre `OutputMode::Xbox360` y `OutputMode::DualShock4`.
//! - Incluye **Rumble Passthrough** lock-free (`RumbleState` atómico) desde las
//!   notificaciones de `vigem-rust` hacia el hilo Engine.
//! - Convención de entrada (`VirtualPadInput`): `+X` derecha, **`+Y` abajo**.
//!   - En **Xbox 360** (`X360Report`), **invierte Y** (`i16::MAX` = arriba, `i16::MIN` = abajo).
//!   - En **DualShock 4** (`Ds4Report`), **NO invierte Y** (`0` = arriba, `128` = centro, `255` = abajo).

use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::thread;

use tracing::{debug, warn};
use vigem_rust::{
    BusError, Client, ClientError, Ds4ButtonFlags, Ds4Dpad, Ds4Report, Ds4SpecialButton,
    DualShock4, TargetHandle, X360Button, X360Report, Xbox360,
};

use crate::hid::dualsense::btn;
use crate::profiles::schema::{InputButton, OutputMode};

/// Entrada normalizada lista para exportar a mando virtual (`Copy`, sin heap).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VirtualPadInput {
    /// `-1.0..=1.0`, `+X` derecha.
    pub lx: f32,
    /// `-1.0..=1.0`, `+Y` abajo (convención interna HID).
    pub ly: f32,
    /// `-1.0..=1.0`, `+X` derecha.
    pub rx: f32,
    /// `-1.0..=1.0`, `+Y` abajo (convención interna HID).
    pub ry: f32,
    pub l2: u8,
    pub r2: u8,
    /// Máscara de botones indexada por `1u32 << InputButton::index()`.
    pub buttons: u32,
}

#[inline]
pub const fn btn_bit(b: InputButton) -> u32 {
    1u32 << b.index()
}

/// Convierte la máscara `hid::dualsense::btn::*` a máscara indexada por `InputButton::index()`.
/// Zero-alloc, tabla implícita en código.
#[inline]
pub fn hid_buttons_to_input_mask(hid_mask: u32, l2_digital: bool, r2_digital: bool) -> u32 {
    let mut out = 0u32;
    if hid_mask & btn::CROSS != 0 {
        out |= btn_bit(InputButton::Cross);
    }
    if hid_mask & btn::CIRCLE != 0 {
        out |= btn_bit(InputButton::Circle);
    }
    if hid_mask & btn::SQUARE != 0 {
        out |= btn_bit(InputButton::Square);
    }
    if hid_mask & btn::TRIANGLE != 0 {
        out |= btn_bit(InputButton::Triangle);
    }
    if hid_mask & btn::L1 != 0 {
        out |= btn_bit(InputButton::L1);
    }
    if hid_mask & btn::R1 != 0 {
        out |= btn_bit(InputButton::R1);
    }
    if l2_digital || (hid_mask & btn::L2_CLICK != 0) {
        out |= btn_bit(InputButton::L2Click);
    }
    if r2_digital || (hid_mask & btn::R2_CLICK != 0) {
        out |= btn_bit(InputButton::R2Click);
    }
    if hid_mask & btn::L3 != 0 {
        out |= btn_bit(InputButton::L3);
    }
    if hid_mask & btn::R3 != 0 {
        out |= btn_bit(InputButton::R3);
    }
    if hid_mask & btn::DPAD_UP != 0 {
        out |= btn_bit(InputButton::DpadUp);
    }
    if hid_mask & btn::DPAD_DOWN != 0 {
        out |= btn_bit(InputButton::DpadDown);
    }
    if hid_mask & btn::DPAD_LEFT != 0 {
        out |= btn_bit(InputButton::DpadLeft);
    }
    if hid_mask & btn::DPAD_RIGHT != 0 {
        out |= btn_bit(InputButton::DpadRight);
    }
    if hid_mask & btn::CREATE != 0 {
        out |= btn_bit(InputButton::Create);
    }
    if hid_mask & btn::OPTIONS != 0 {
        out |= btn_bit(InputButton::Options);
    }
    if hid_mask & btn::PS != 0 {
        out |= btn_bit(InputButton::Ps);
    }
    if hid_mask & btn::TOUCHPAD != 0 {
        out |= btn_bit(InputButton::TouchpadClick);
    }
    if hid_mask & btn::MUTE != 0 {
        out |= btn_bit(InputButton::Mute);
    }
    if hid_mask & btn::FN_LEFT != 0 {
        out |= btn_bit(InputButton::FnLeft);
    }
    if hid_mask & btn::FN_RIGHT != 0 {
        out |= btn_bit(InputButton::FnRight);
    }
    if hid_mask & btn::PADDLE_LEFT != 0 {
        out |= btn_bit(InputButton::PaddleLeft);
    }
    if hid_mask & btn::PADDLE_RIGHT != 0 {
        out |= btn_bit(InputButton::PaddleRight);
    }
    out
}

/// Convierte eje `[-1.0, 1.0]` a `i16` de XInput (`-32768..=32767`).
#[inline]
pub fn f32_to_xinput_axis(v: f32) -> i16 {
    let c = v.clamp(-1.0, 1.0);
    if c >= 0.0 {
        (c * 32767.0).round() as i16
    } else {
        (c * 32768.0).round() as i16
    }
}

/// Convierte eje `[-1.0, 1.0]` a `u8` de DS4 (`0..=255`, `128` = centro).
#[inline]
pub fn f32_to_ds4_axis(v: f32) -> u8 {
    let c = v.clamp(-1.0, 1.0);
    if c == 0.0 {
        128
    } else if c > 0.0 {
        (128.0 + c * 127.0).round().clamp(0.0, 255.0) as u8
    } else {
        (128.0 + c * 128.0).round().clamp(0.0, 255.0) as u8
    }
}

#[inline]
fn dpad_from_mask(mask: u32) -> Ds4Dpad {
    let up = mask & btn_bit(InputButton::DpadUp) != 0;
    let down = mask & btn_bit(InputButton::DpadDown) != 0;
    let left = mask & btn_bit(InputButton::DpadLeft) != 0;
    let right = mask & btn_bit(InputButton::DpadRight) != 0;
    match (up, right, down, left) {
        (true, false, false, false) => Ds4Dpad::North,
        (true, true, false, false) => Ds4Dpad::NorthEast,
        (false, true, false, false) => Ds4Dpad::East,
        (false, true, true, false) => Ds4Dpad::SouthEast,
        (false, false, true, false) => Ds4Dpad::South,
        (false, false, true, true) => Ds4Dpad::SouthWest,
        (false, false, false, true) => Ds4Dpad::West,
        (true, false, false, true) => Ds4Dpad::NorthWest,
        _ => Ds4Dpad::Neutral,
    }
}

/// Construye un `X360Report`. **Invierte el eje Y** porque XInput usa `+Y` arriba.
pub fn build_x360_report(inp: &VirtualPadInput) -> X360Report {
    let m = inp.buttons;
    let mut b = X360Button::empty();
    if m & btn_bit(InputButton::Cross) != 0 {
        b |= X360Button::A;
    }
    if m & btn_bit(InputButton::Circle) != 0 {
        b |= X360Button::B;
    }
    if m & btn_bit(InputButton::Square) != 0 {
        b |= X360Button::X;
    }
    if m & btn_bit(InputButton::Triangle) != 0 {
        b |= X360Button::Y;
    }
    if m & btn_bit(InputButton::L1) != 0 {
        b |= X360Button::LEFT_SHOULDER;
    }
    if m & btn_bit(InputButton::R1) != 0 {
        b |= X360Button::RIGHT_SHOULDER;
    }
    if m & btn_bit(InputButton::L3) != 0 {
        b |= X360Button::LEFT_THUMB;
    }
    if m & btn_bit(InputButton::R3) != 0 {
        b |= X360Button::RIGHT_THUMB;
    }
    if m & btn_bit(InputButton::Create) != 0 {
        b |= X360Button::BACK;
    }
    if m & btn_bit(InputButton::Options) != 0 {
        b |= X360Button::START;
    }
    if m & btn_bit(InputButton::Ps) != 0 {
        b |= X360Button::GUIDE;
    }
    if m & btn_bit(InputButton::DpadUp) != 0 {
        b |= X360Button::DPAD_UP;
    }
    if m & btn_bit(InputButton::DpadDown) != 0 {
        b |= X360Button::DPAD_DOWN;
    }
    if m & btn_bit(InputButton::DpadLeft) != 0 {
        b |= X360Button::DPAD_LEFT;
    }
    if m & btn_bit(InputButton::DpadRight) != 0 {
        b |= X360Button::DPAD_RIGHT;
    }

    X360Report {
        buttons: b,
        left_trigger: inp.l2,
        right_trigger: inp.r2,
        thumb_lx: f32_to_xinput_axis(inp.lx),
        thumb_ly: f32_to_xinput_axis(-inp.ly), // Pitfall #7: invertir Y para XInput
        thumb_rx: f32_to_xinput_axis(inp.rx),
        thumb_ry: f32_to_xinput_axis(-inp.ry), // Pitfall #7: invertir Y para XInput
    }
}

/// Construye un `Ds4Report`. **No invierte Y** (en DS4 `0` es arriba, `255` es abajo).
pub fn build_ds4_report(inp: &VirtualPadInput) -> Ds4Report {
    let m = inp.buttons;
    let mut flags = Ds4ButtonFlags::empty();
    if m & btn_bit(InputButton::Cross) != 0 {
        flags |= Ds4ButtonFlags::CROSS;
    }
    if m & btn_bit(InputButton::Circle) != 0 {
        flags |= Ds4ButtonFlags::CIRCLE;
    }
    if m & btn_bit(InputButton::Square) != 0 {
        flags |= Ds4ButtonFlags::SQUARE;
    }
    if m & btn_bit(InputButton::Triangle) != 0 {
        flags |= Ds4ButtonFlags::TRIANGLE;
    }
    if m & btn_bit(InputButton::L1) != 0 {
        flags |= Ds4ButtonFlags::SHOULDER_LEFT;
    }
    if m & btn_bit(InputButton::R1) != 0 {
        flags |= Ds4ButtonFlags::SHOULDER_RIGHT;
    }
    if inp.l2 > 0 || (m & btn_bit(InputButton::L2Click) != 0) {
        flags |= Ds4ButtonFlags::TRIGGER_LEFT;
    }
    if inp.r2 > 0 || (m & btn_bit(InputButton::R2Click) != 0) {
        flags |= Ds4ButtonFlags::TRIGGER_RIGHT;
    }
    if m & btn_bit(InputButton::L3) != 0 {
        flags |= Ds4ButtonFlags::THUMB_LEFT;
    }
    if m & btn_bit(InputButton::R3) != 0 {
        flags |= Ds4ButtonFlags::THUMB_RIGHT;
    }
    if m & btn_bit(InputButton::Create) != 0 {
        flags |= Ds4ButtonFlags::SHARE;
    }
    if m & btn_bit(InputButton::Options) != 0 {
        flags |= Ds4ButtonFlags::OPTIONS;
    }

    let mut special = Ds4SpecialButton::empty();
    if m & btn_bit(InputButton::Ps) != 0 {
        special |= Ds4SpecialButton::PS;
    }
    if m & btn_bit(InputButton::TouchpadClick) != 0 {
        special |= Ds4SpecialButton::TOUCHPAD;
    }

    let mut report = Ds4Report {
        thumb_lx: f32_to_ds4_axis(inp.lx),
        thumb_ly: f32_to_ds4_axis(inp.ly), // NO invertir Y en DS4
        thumb_rx: f32_to_ds4_axis(inp.rx),
        thumb_ry: f32_to_ds4_axis(inp.ry),
        trigger_left: inp.l2,
        trigger_right: inp.r2,
        special,
        ..Ds4Report::default()
    };
    report.set_buttons(flags);
    report.set_dpad(dpad_from_mask(m));
    report
}

/// Estado atómico de vibración (large/left en byte alto, small/right en byte bajo).
#[derive(Debug, Default)]
pub struct RumbleState(AtomicU16);

impl RumbleState {
    pub const fn new() -> Self {
        Self(AtomicU16::new(0))
    }

    #[inline]
    pub fn store(&self, large_left: u8, small_right: u8) {
        let packed = ((large_left as u16) << 8) | (small_right as u16);
        self.0.store(packed, Ordering::Relaxed);
    }

    /// Devuelve `(large_left, small_right)`.
    #[inline]
    pub fn load(&self) -> (u8, u8) {
        let packed = self.0.load(Ordering::Relaxed);
        ((packed >> 8) as u8, (packed & 0xFF) as u8)
    }

    #[inline]
    pub fn reset(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
}

enum ActiveTarget {
    None,
    X360(TargetHandle<Xbox360>),
    Ds4(TargetHandle<DualShock4>),
}

/// Controlador virtual ViGEmBus con soporte dinámico X360 / DS4 y Rumble Passthrough.
pub struct VirtualController {
    client: Option<Client>,
    target: ActiveTarget,
    rumble: Arc<RumbleState>,
}

impl VirtualController {
    pub fn new() -> Self {
        Self {
            client: None,
            target: ActiveTarget::None,
            rumble: Arc::new(RumbleState::new()),
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        !matches!(self.target, ActiveTarget::None)
    }

    #[inline]
    pub fn active_mode(&self) -> Option<OutputMode> {
        match self.target {
            ActiveTarget::None => None,
            ActiveTarget::X360(_) => Some(OutputMode::Xbox360),
            ActiveTarget::Ds4(_) => Some(OutputMode::DualShock4),
        }
    }

    /// Última vibración recibida desde el juego `(large_left, small_right)`.
    #[inline]
    pub fn rumble(&self) -> (u8, u8) {
        self.rumble.load()
    }

    /// Asegura que exista un mando virtual conectado en el `mode` solicitado.
    pub fn ensure_mode(&mut self, mode: OutputMode) -> Result<(), ClientError> {
        if self.active_mode() == Some(mode) {
            return Ok(());
        }

        // Desconectar el anterior limpiamente antes de crear el nuevo.
        self.unplug_target_only();

        let client = match self.client.as_ref() {
            Some(c) => c,
            None => {
                let c = Client::connect()?;
                self.client = Some(c);
                self.client.as_ref().expect("just inserted")
            }
        };

        match mode {
            OutputMode::Xbox360 => {
                let pending = client.new_x360_target().plug()?;
                let pad = pending
                    .wait_for_ready()
                    .unwrap_or_else(|_| pending.assume_ready());
                let rumble_clone = Arc::clone(&self.rumble);
                match pad.register_notification() {
                    Ok(rx) => {
                        let _ = thread::Builder::new()
                            .name("sticky-rumble-x360".to_string())
                            .spawn(move || {
                                while let Ok(n) = rx.recv() {
                                    rumble_clone.store(n.large_motor, n.small_motor);
                                }
                                rumble_clone.reset();
                            });
                    }
                    Err(e) => warn!("No se pudo suscribir a notificaciones rumble X360: {e}"),
                }
                debug!("Mando virtual Xbox 360 conectado (serial {})", pad.serial_no());
                self.target = ActiveTarget::X360(pad);
            }
            OutputMode::DualShock4 => {
                let pending = client.new_ds4_target().plug()?;
                let pad = pending
                    .wait_for_ready()
                    .unwrap_or_else(|_| pending.assume_ready());
                let rumble_clone = Arc::clone(&self.rumble);
                match pad.register_notification() {
                    Ok(rx) => {
                        let _ = thread::Builder::new()
                            .name("sticky-rumble-ds4".to_string())
                            .spawn(move || {
                                while let Ok(n) = rx.recv() {
                                    rumble_clone.store(n.large_motor, n.small_motor);
                                }
                                rumble_clone.reset();
                            });
                    }
                    Err(e) => warn!("No se pudo suscribir a notificaciones rumble DS4: {e}"),
                }
                debug!("Mando virtual DualShock 4 conectado (serial {})", pad.serial_no());
                self.target = ActiveTarget::Ds4(pad);
            }
        }
        Ok(())
    }

    /// Envía el estado al mando virtual (creándolo/cambiándolo si hace falta).
    /// Ignora `BusError::TargetNotReady` transitorio.
    pub fn submit(&mut self, mode: OutputMode, input: &VirtualPadInput) -> Result<(), ClientError> {
        if let Err(err) = self.ensure_mode(mode) {
            if matches!(err, ClientError::Bus(BusError::DeviceGone { .. })) {
                self.client = None;
            }
            return Err(err);
        }

        let res = match &self.target {
            ActiveTarget::X360(pad) => pad.update(&build_x360_report(input)),
            ActiveTarget::Ds4(pad) => pad.update(&build_ds4_report(input)),
            ActiveTarget::None => return Ok(()),
        };

        match res {
            Ok(()) => Ok(()),
            Err(ClientError::Bus(BusError::TargetNotReady { .. })) => Ok(()),
            Err(err @ ClientError::TargetDoesNotExist { .. }) => {
                self.unplug_target_only();
                Err(err)
            }
            Err(err @ ClientError::Bus(BusError::DeviceGone { .. })) => {
                self.unplug_target_only();
                self.client = None;
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    fn unplug_target_only(&mut self) {
        self.rumble.reset();
        let prev = std::mem::replace(&mut self.target, ActiveTarget::None);
        match prev {
            ActiveTarget::X360(pad) => {
                let _ = pad.update(&X360Report::default());
                let _ = pad.unplug();
            }
            ActiveTarget::Ds4(pad) => {
                let _ = pad.update(&Ds4Report::default());
                let _ = pad.unplug();
            }
            ActiveTarget::None => {}
        }
    }

    /// Envía estado neutro y desconecta el mando virtual.
    pub fn disconnect(&mut self) {
        self.unplug_target_only();
    }
}

impl Default for VirtualController {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for VirtualController {
    fn drop(&mut self) {
        self.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x360_inverts_y_axis() {
        let inp = VirtualPadInput {
            lx: -1.0,
            ly: -1.0, // arriba en HID
            rx: 1.0,
            ry: 1.0, // abajo en HID
            ..Default::default()
        };
        let r = build_x360_report(&inp);
        assert_eq!(r.thumb_lx, i16::MIN);
        assert_eq!(r.thumb_ly, i16::MAX);
        assert_eq!(r.thumb_rx, i16::MAX);
        assert_eq!(r.thumb_ry, i16::MIN);

        let neutral = build_x360_report(&VirtualPadInput::default());
        assert_eq!((neutral.thumb_lx, neutral.thumb_ly), (0, 0));
    }

    #[test]
    fn ds4_preserves_y_axis_orientation() {
        let inp = VirtualPadInput {
            lx: -1.0,
            ly: -1.0, // arriba en HID -> 0 en DS4
            rx: 1.0,
            ry: 1.0, // abajo en HID -> 255 en DS4
            ..Default::default()
        };
        let r = build_ds4_report(&inp);
        assert_eq!(r.thumb_lx, 0);
        assert_eq!(r.thumb_ly, 0);
        assert_eq!(r.thumb_rx, 255);
        assert_eq!(r.thumb_ry, 255);

        let neutral = build_ds4_report(&VirtualPadInput::default());
        assert_eq!((neutral.thumb_lx, neutral.thumb_ly), (128, 128));
    }

    #[test]
    fn buttons_and_dpad_map_correctly_for_x360_and_ds4() {
        let hid_mask = btn::CROSS | btn::TRIANGLE | btn::L1 | btn::OPTIONS | btn::PS | btn::DPAD_UP | btn::DPAD_RIGHT;
        let mapped = hid_buttons_to_input_mask(hid_mask, false, true);
        let inp = VirtualPadInput {
            buttons: mapped,
            r2: 200,
            ..Default::default()
        };

        let x = build_x360_report(&inp);
        assert!(x.buttons.contains(X360Button::A));
        assert!(x.buttons.contains(X360Button::Y));
        assert!(x.buttons.contains(X360Button::LEFT_SHOULDER));
        assert!(x.buttons.contains(X360Button::START));
        assert!(x.buttons.contains(X360Button::GUIDE));
        assert!(x.buttons.contains(X360Button::DPAD_UP | X360Button::DPAD_RIGHT));
        assert_eq!(x.right_trigger, 200);

        let d = build_ds4_report(&inp);
        assert!(d.buttons.contains(Ds4ButtonFlags::CROSS));
        assert!(d.buttons.contains(Ds4ButtonFlags::TRIANGLE));
        assert!(d.buttons.contains(Ds4ButtonFlags::SHOULDER_LEFT));
        assert!(d.buttons.contains(Ds4ButtonFlags::OPTIONS));
        assert!(d.buttons.contains(Ds4ButtonFlags::TRIGGER_RIGHT));
        assert!(!d.buttons.contains(Ds4ButtonFlags::TRIGGER_LEFT));
        assert!(d.special.contains(Ds4SpecialButton::PS));
        assert_eq!(d.buttons.dpad(), Ds4Dpad::NorthEast);
        assert_eq!(d.trigger_right, 200);
    }

    #[test]
    fn rumble_state_roundtrip() {
        let r = RumbleState::new();
        assert_eq!(r.load(), (0, 0));
        r.store(220, 45);
        assert_eq!(r.load(), (220, 45));
        r.reset();
        assert_eq!(r.load(), (0, 0));
    }
}

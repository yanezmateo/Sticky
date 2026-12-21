//! Descubrimiento y parser DualSense USB/BT (Fase 1).
//!
//! El parser es zero-alloc. Los botones se exponen como máscara de bits (`btn::*`);
//! la Fase 2 definirá `InputButton` en `profiles::schema` y mapeará desde aquí.

use std::ffi::CString;

use hidapi::{HidApi, HidDevice};
use thiserror::Error;

use super::output::{
    build_bt_report, build_usb_report, OutputState, BT_OUTPUT_LEN, USB_OUTPUT_LEN,
};

pub const VID_SONY: u16 = 0x054C;
pub const PID_DUALSENSE: u16 = 0x0CE6;
pub const PID_DUALSENSE_EDGE: u16 = 0x0DF2;

pub const USB_INPUT_LEN: usize = 64;
pub const BT_INPUT_LEN: usize = 78;
pub const BT_SHORT_INPUT_LEN: usize = 10;
pub const FEATURE_05_LEN: usize = 41;

/// Máscaras de botones (bit por botón).
pub mod btn {
    pub const SQUARE: u32 = 1 << 0;
    pub const CROSS: u32 = 1 << 1;
    pub const CIRCLE: u32 = 1 << 2;
    pub const TRIANGLE: u32 = 1 << 3;
    pub const L1: u32 = 1 << 4;
    pub const R1: u32 = 1 << 5;
    pub const L2_CLICK: u32 = 1 << 6;
    pub const R2_CLICK: u32 = 1 << 7;
    pub const CREATE: u32 = 1 << 8;
    pub const OPTIONS: u32 = 1 << 9;
    pub const L3: u32 = 1 << 10;
    pub const R3: u32 = 1 << 11;
    pub const PS: u32 = 1 << 12;
    pub const TOUCHPAD: u32 = 1 << 13;
    pub const MUTE: u32 = 1 << 14;
    pub const DPAD_UP: u32 = 1 << 15;
    pub const DPAD_DOWN: u32 = 1 << 16;
    pub const DPAD_LEFT: u32 = 1 << 17;
    pub const DPAD_RIGHT: u32 = 1 << 18;
    // Exclusivos DualSense Edge (0x0DF2)
    pub const FN_LEFT: u32 = 1 << 19;
    pub const FN_RIGHT: u32 = 1 << 20;
    pub const PADDLE_LEFT: u32 = 1 << 21;
    pub const PADDLE_RIGHT: u32 = 1 << 22;

    pub const EDGE_ONLY: u32 = FN_LEFT | FN_RIGHT | PADDLE_LEFT | PADDLE_RIGHT;
    pub const DPAD_ALL: u32 = DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT;
}

#[derive(Debug, Error)]
pub enum DualSenseError {
    #[error("HID: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error("reporte demasiado corto: {0} bytes")]
    TooShort(usize),
    #[error("reporte BT corto 0x01 (10 bytes): falta activar el reporte extendido")]
    ShortBluetoothReport,
    #[error("Report ID desconocido: {0:#04x}")]
    UnknownReport(u8),
    #[error("el mando no entregó el reporte extendido 0x31 tras leer el Feature Report 0x05")]
    BluetoothNotExtended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Usb,
    Bluetooth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChargeStatus {
    #[default]
    Discharging,
    Charging,
    Full,
    /// Valor `> 2` en el nibble alto: anomalía térmica / de voltaje.
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    /// `0..=100`.
    pub percent: u8,
    pub status: ChargeStatus,
}

/// Estado de entrada ya parseado (`Copy`, sin heap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputState {
    pub lx: u8,
    pub ly: u8,
    pub rx: u8,
    pub ry: u8,
    pub l2: u8,
    pub r2: u8,
    pub buttons: u32,
    pub seq: u8,
    pub battery: Battery,
    pub transport: Transport,
}

/// Parser común: `p` es el payload tras el/los byte(s) de cabecera
/// (USB: `&buf[1..]`; BT: `&buf[2..]`). Debe tener ≥ 53 bytes.
fn parse_common(p: &[u8], is_edge: bool, transport: Transport) -> InputState {
    let hat = p[7] & 0x0F;
    let (up, right, down, left) = match hat {
        0 => (true, false, false, false),
        1 => (true, true, false, false),
        2 => (false, true, false, false),
        3 => (false, true, true, false),
        4 => (false, false, true, false),
        5 => (false, false, true, true),
        6 => (false, false, false, true),
        7 => (true, false, false, true),
        _ => (false, false, false, false),
    };

    let mut b = 0u32;
    let mut set = |cond: bool, mask: u32| {
        if cond {
            b |= mask;
        }
    };
    set(up, btn::DPAD_UP);
    set(right, btn::DPAD_RIGHT);
    set(down, btn::DPAD_DOWN);
    set(left, btn::DPAD_LEFT);
    set(p[7] & 0x10 != 0, btn::SQUARE);
    set(p[7] & 0x20 != 0, btn::CROSS);
    set(p[7] & 0x40 != 0, btn::CIRCLE);
    set(p[7] & 0x80 != 0, btn::TRIANGLE);
    set(p[8] & 0x01 != 0, btn::L1);
    set(p[8] & 0x02 != 0, btn::R1);
    set(p[8] & 0x04 != 0, btn::L2_CLICK);
    set(p[8] & 0x08 != 0, btn::R2_CLICK);
    set(p[8] & 0x10 != 0, btn::CREATE);
    set(p[8] & 0x20 != 0, btn::OPTIONS);
    set(p[8] & 0x40 != 0, btn::L3);
    set(p[8] & 0x80 != 0, btn::R3);
    set(p[9] & 0x01 != 0, btn::PS);
    set(p[9] & 0x02 != 0, btn::TOUCHPAD);
    set(p[9] & 0x04 != 0, btn::MUTE);
    if is_edge {
        set(p[9] & 0x10 != 0, btn::FN_LEFT);
        set(p[9] & 0x20 != 0, btn::FN_RIGHT);
        set(p[9] & 0x40 != 0, btn::PADDLE_LEFT);
        set(p[9] & 0x80 != 0, btn::PADDLE_RIGHT);
    }

    InputState {
        lx: p[0],
        ly: p[1],
        rx: p[2],
        ry: p[3],
        l2: p[4],
        r2: p[5],
        buttons: b,
        seq: p[6],
        battery: parse_battery(p[52]),
        transport,
    }
}

/// Nibble bajo: nivel `0..=10`; nibble alto: `0` descarga, `1` carga, `2` completa,
/// `> 2` anomalía (sin pánico).
pub fn parse_battery(byte: u8) -> Battery {
    let level = (byte & 0x0F).min(10);
    let percent = (level * 10 + 5).min(100);
    match byte >> 4 {
        0 => Battery { percent, status: ChargeStatus::Discharging },
        1 => Battery { percent, status: ChargeStatus::Charging },
        2 => Battery { percent: 100, status: ChargeStatus::Full },
        _ => Battery { percent, status: ChargeStatus::Error },
    }
}

/// Parsea un Input Report completo (`0x01` USB de 64 B, `0x31` BT de 78 B).
pub fn parse_input(buf: &[u8], is_edge: bool) -> Result<InputState, DualSenseError> {
    let Some(&id) = buf.first() else {
        return Err(DualSenseError::TooShort(0));
    };
    match id {
        0x01 if buf.len() >= USB_INPUT_LEN => Ok(parse_common(&buf[1..], is_edge, Transport::Usb)),
        0x01 if buf.len() == BT_SHORT_INPUT_LEN => Err(DualSenseError::ShortBluetoothReport),
        0x01 => Err(DualSenseError::TooShort(buf.len())),
        0x31 if buf.len() >= BT_INPUT_LEN => {
            Ok(parse_common(&buf[2..], is_edge, Transport::Bluetooth))
        }
        0x31 => Err(DualSenseError::TooShort(buf.len())),
        other => Err(DualSenseError::UnknownReport(other)),
    }
}

/// Mando encontrado durante la enumeración.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub path: CString,
    pub transport: Transport,
    pub product_id: u16,
    pub serial: Option<String>,
}

impl Candidate {
    pub fn is_edge(&self) -> bool {
        self.product_id == PID_DUALSENSE_EDGE
    }
}

/// Clasifica el transporte por el Device Interface Path de Windows.
pub fn transport_from_path(path: &str) -> Transport {
    let p = path.to_ascii_lowercase();
    if p.contains("bth") || p.contains("00001124-0000-1000-8000-00805f9b34fb") {
        Transport::Bluetooth
    } else {
        Transport::Usb
    }
}

/// Enumera DualSense (filtrando por Gamepad `0x0001/0x0005`).
pub fn discover(api: &HidApi) -> Vec<Candidate> {
    api.device_list()
        .filter(|d| {
            d.vendor_id() == VID_SONY
                && (d.product_id() == PID_DUALSENSE || d.product_id() == PID_DUALSENSE_EDGE)
                && d.usage_page() == 0x0001
                && d.usage() == 0x0005
        })
        .map(|d| Candidate {
            path: d.path().to_owned(),
            transport: transport_from_path(&d.path().to_string_lossy()),
            product_id: d.product_id(),
            serial: d.serial_number().map(str::to_owned),
        })
        .collect()
}

/// Devuelve los candidatos ordenados: USB primero, luego Bluetooth.
pub fn ordered_candidates(cands: &[Candidate]) -> Vec<&Candidate> {
    let mut ordered: Vec<&Candidate> = cands
        .iter()
        .filter(|c| c.transport == Transport::Usb)
        .collect();
    ordered.extend(cands.iter().filter(|c| c.transport == Transport::Bluetooth));
    ordered
}

/// Elige el candidato preferido: USB antes que Bluetooth (evita leer el mismo
/// mando por dos interfaces).
pub fn pick_preferred(cands: &[Candidate]) -> Option<&Candidate> {
    ordered_candidates(cands).into_iter().next()
}

/// DualSense abierto, con buffers fijos para lectura/escritura sin asignaciones.
pub struct DualSense {
    dev: HidDevice,
    pub transport: Transport,
    pub product_id: u16,
    in_buf: [u8; BT_INPUT_LEN],
    usb_out: [u8; USB_OUTPUT_LEN],
    bt_out: [u8; BT_OUTPUT_LEN],
    out_seq: u8,
}

impl DualSense {
    /// Abre el mando; en BT lee el Feature Report `0x05` para activar el reporte
    /// extendido `0x31` y reintenta una vez si sigue llegando el corto `0x01`.
    pub fn open(api: &HidApi, cand: &Candidate) -> Result<Self, DualSenseError> {
        let dev = api.open_path(&cand.path)?;
        let mut ds = Self {
            dev,
            transport: cand.transport,
            product_id: cand.product_id,
            in_buf: [0; BT_INPUT_LEN],
            usb_out: [0; USB_OUTPUT_LEN],
            bt_out: [0; BT_OUTPUT_LEN],
            out_seq: 0,
        };
        if ds.transport == Transport::Bluetooth {
            ds.activate_bluetooth_extended()?;
        }
        Ok(ds)
    }

    fn read_feature_05(&self) -> Result<(), DualSenseError> {
        let mut f = [0u8; FEATURE_05_LEN];
        f[0] = 0x05;
        self.dev.get_feature_report(&mut f)?;
        Ok(())
    }

    fn activate_bluetooth_extended(&mut self) -> Result<(), DualSenseError> {
        for _ in 0..2 {
            self.read_feature_05()?;
            for _ in 0..5 {
                let n = self.dev.read_timeout(&mut self.in_buf, 50)?;
                if n > 0 && self.in_buf[0] == 0x31 {
                    return Ok(());
                }
            }
        }
        Err(DualSenseError::BluetoothNotExtended)
    }

    pub fn is_edge(&self) -> bool {
        self.product_id == PID_DUALSENSE_EDGE
    }

    /// Lee y parsea un reporte. `Ok(None)` si expiró el timeout. Zero-alloc.
    pub fn read_input(&mut self, timeout_ms: i32) -> Result<Option<InputState>, DualSenseError> {
        let n = self.dev.read_timeout(&mut self.in_buf, timeout_ms)?;
        if n == 0 {
            return Ok(None);
        }
        parse_input(&self.in_buf[..n], self.is_edge()).map(Some)
    }

    /// Envía LED + vibración (USB `0x02` / BT `0x31`). El rate-limit lo aplica
    /// el llamador con `OutputLimiter`.
    pub fn send_output(&mut self, state: &OutputState) -> Result<(), DualSenseError> {
        match self.transport {
            Transport::Usb => {
                build_usb_report(state, &mut self.usb_out);
                self.dev.write(&self.usb_out)?;
            }
            Transport::Bluetooth => {
                build_bt_report(state, self.out_seq, &mut self.bt_out);
                self.out_seq = (self.out_seq + 1) & 0x0F;
                self.dev.write(&self.bt_out)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Payload común (53 bytes) de ejemplo.
    fn payload() -> [u8; 53] {
        let mut p = [0u8; 53];
        p[0] = 0; // LX
        p[1] = 128; // LY
        p[2] = 255; // RX
        p[3] = 64; // RY
        p[4] = 200; // L2
        p[5] = 10; // R2
        p[6] = 42; // seq
        p[7] = 0x20 | 0x02; // Cross + hat E
        p[8] = 0x01 | 0x20 | 0x80; // L1 + Options + R3
        p[9] = 0x01 | 0x10 | 0x40 | 0x80; // PS + FnLeft + PaddleLeft + PaddleRight
        p[52] = 0x1A; // cargando, nivel 10
        p
    }

    fn usb_buf() -> [u8; 64] {
        let mut b = [0u8; 64];
        b[0] = 0x01;
        b[1..54].copy_from_slice(&payload());
        b
    }

    fn bt_buf() -> [u8; 78] {
        let mut b = [0u8; 78];
        b[0] = 0x31;
        b[1] = 0x01;
        b[2..55].copy_from_slice(&payload());
        b
    }

    #[test]
    fn usb_offsets() {
        let b = usb_buf();
        assert_eq!(b[53], 0x1A); // batería en [53]
        let s = parse_input(&b, false).unwrap();
        assert_eq!((s.lx, s.ly, s.rx, s.ry), (0, 128, 255, 64));
        assert_eq!((s.l2, s.r2, s.seq), (200, 10, 42));
        assert_eq!(s.transport, Transport::Usb);
        assert_ne!(s.buttons & btn::CROSS, 0);
        assert_ne!(s.buttons & btn::DPAD_RIGHT, 0);
        assert_eq!(s.buttons & btn::DPAD_UP, 0);
        assert_ne!(s.buttons & btn::L1, 0);
        assert_ne!(s.buttons & btn::OPTIONS, 0);
        assert_ne!(s.buttons & btn::R3, 0);
        assert_ne!(s.buttons & btn::PS, 0);
        assert_eq!(s.battery, Battery { percent: 100, status: ChargeStatus::Charging });
    }

    #[test]
    fn bt_offsets_plus_one() {
        let b = bt_buf();
        assert_eq!(b[54], 0x1A); // batería en [54]
        let s = parse_input(&b, false).unwrap();
        assert_eq!((s.lx, s.ly, s.rx, s.ry), (0, 128, 255, 64));
        assert_eq!(s.transport, Transport::Bluetooth);
        assert_eq!(s.battery.status, ChargeStatus::Charging);
        assert_ne!(s.buttons & btn::CROSS, 0);
    }

    #[test]
    fn usb_and_bt_parse_identically() {
        let u = parse_input(&usb_buf(), true).unwrap();
        let t = parse_input(&bt_buf(), true).unwrap();
        assert_eq!(u.buttons, t.buttons);
        assert_eq!((u.lx, u.ly, u.rx, u.ry, u.l2, u.r2), (t.lx, t.ly, t.rx, t.ry, t.l2, t.r2));
        assert_eq!(u.battery, t.battery);
    }

    #[test]
    fn edge_buttons_only_on_edge() {
        let edge = parse_input(&bt_buf(), true).unwrap();
        assert_ne!(edge.buttons & btn::FN_LEFT, 0);
        assert_eq!(edge.buttons & btn::FN_RIGHT, 0);
        assert_ne!(edge.buttons & btn::PADDLE_LEFT, 0);
        assert_ne!(edge.buttons & btn::PADDLE_RIGHT, 0);
        let std = parse_input(&bt_buf(), false).unwrap();
        assert_eq!(std.buttons & btn::EDGE_ONLY, 0);
    }

    #[test]
    fn dpad_hat_all_positions() {
        let cases = [
            (0u8, btn::DPAD_UP),
            (1, btn::DPAD_UP | btn::DPAD_RIGHT),
            (2, btn::DPAD_RIGHT),
            (3, btn::DPAD_DOWN | btn::DPAD_RIGHT),
            (4, btn::DPAD_DOWN),
            (5, btn::DPAD_DOWN | btn::DPAD_LEFT),
            (6, btn::DPAD_LEFT),
            (7, btn::DPAD_UP | btn::DPAD_LEFT),
            (8, 0),
        ];
        for (hat, expected) in cases {
            let mut b = usb_buf();
            b[8] = hat;
            let s = parse_input(&b, false).unwrap();
            assert_eq!(s.buttons & btn::DPAD_ALL, expected, "hat {hat}");
        }
    }

    #[test]
    fn battery_states_and_anomalies() {
        assert_eq!(parse_battery(0x00), Battery { percent: 5, status: ChargeStatus::Discharging });
        assert_eq!(parse_battery(0x05), Battery { percent: 55, status: ChargeStatus::Discharging });
        assert_eq!(parse_battery(0x0A).percent, 100);
        assert_eq!(parse_battery(0x0F).percent, 100); // nivel > 10 saturado, sin pánico
        assert_eq!(parse_battery(0x20), Battery { percent: 100, status: ChargeStatus::Full });
        assert_eq!(parse_battery(0xA5).status, ChargeStatus::Error);
        assert_eq!(parse_battery(0xFF).status, ChargeStatus::Error);
    }

    #[test]
    fn short_and_invalid_reports() {
        let mut short = [0u8; 10];
        short[0] = 0x01;
        assert!(matches!(parse_input(&short, false), Err(DualSenseError::ShortBluetoothReport)));
        assert!(matches!(parse_input(&[], false), Err(DualSenseError::TooShort(0))));
        assert!(matches!(parse_input(&[0x31; 20], false), Err(DualSenseError::TooShort(20))));
        assert!(matches!(parse_input(&[0x77; 64], false), Err(DualSenseError::UnknownReport(0x77))));
    }

    #[test]
    fn transport_detection_from_path() {
        assert_eq!(
            transport_from_path(r"\\?\hid#vid_054c&pid_0ce6&mi_03#7&abc&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"),
            Transport::Usb
        );
        assert_eq!(
            transport_from_path(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_dev_vid&02054c_pid&0ce6#8&1&0&0000"),
            Transport::Bluetooth
        );
    }

    #[test]
    fn usb_preferred_over_bluetooth() {
        let mk = |t, p: &str| Candidate {
            path: CString::new(p).unwrap(),
            transport: t,
            product_id: PID_DUALSENSE,
            serial: None,
        };
        let c = [mk(Transport::Bluetooth, "bt"), mk(Transport::Usb, "usb")];
        assert_eq!(pick_preferred(&c).unwrap().path.to_str().unwrap(), "usb");
        let ordered = ordered_candidates(&c);
        assert_eq!(ordered.len(), 2);
        assert_eq!(ordered[0].path.to_str().unwrap(), "usb");
        assert_eq!(ordered[1].path.to_str().unwrap(), "bt");
        assert!(pick_preferred(&[]).is_none());
    }
}

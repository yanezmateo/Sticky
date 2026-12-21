//! Output Reports USB (0x02) y BT (0x31, con CRC-32) para LED RGB y vibración (Fase 1).
//!
//! Todos los constructores escriben sobre buffers de tamaño fijo provistos por el
//! llamador (sin asignaciones). `fill_output_common` rellena el bloque común de 47
//! bytes: en USB vive en `buf[1..48]` y en BT en `buf[3..50]` (desplazamiento `+2`).

use std::time::{Duration, Instant};

pub const USB_OUTPUT_REPORT_ID: u8 = 0x02;
pub const BT_OUTPUT_REPORT_ID: u8 = 0x31;
pub const USB_OUTPUT_LEN: usize = 48;
pub const BT_OUTPUT_LEN: usize = 78;
/// Tag obligatorio en `buf[2]` del Output Report Bluetooth.
pub const DS_OUTPUT_TAG: u8 = 0x10;
/// Header HID BT (no incluido en el buffer) que prefija el cálculo del CRC-32.
pub const BT_CRC_HEADER: u8 = 0xA2;
/// Tamaño del bloque común (`dualsense_output_report_common`).
pub const COMMON_LEN: usize = 47;

/// Intervalo mínimo entre Output Reports (~60 Hz).
pub const MIN_OUTPUT_INTERVAL: Duration = Duration::from_micros(16_667);

/// Estado deseado de LED y vibración.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OutputState {
    pub lightbar: [u8; 3],
    /// Bitmask de Player LEDs (5 bits).
    pub player_leds: u8,
    /// Motor derecho (alta frecuencia / débil).
    pub rumble_right: u8,
    /// Motor izquierdo (baja frecuencia / fuerte).
    pub rumble_left: u8,
}

/// Rellena el bloque común. Offsets relativos al bloque:
/// `[0]` valid_flag0, `[1]` valid_flag1, `[2]` motor derecho, `[3]` motor izquierdo,
/// `[38]` valid_flag2, `[41]` lightbar_setup, `[43]` player LEDs, `[44..47]` RGB.
pub fn fill_output_common(common: &mut [u8; COMMON_LEN], s: &OutputState) {
    common.fill(0);
    common[0] = 0x03;
    common[1] = 0x04 | 0x10; // LED RGB + Player LEDs
    common[2] = s.rumble_right;
    common[3] = s.rumble_left;
    common[38] = 0x02; // LIGHTBAR_SETUP_CONTROL_ENABLE
    common[41] = 0x02; // LIGHT_OUT
    common[43] = s.player_leds;
    common[44] = s.lightbar[0];
    common[45] = s.lightbar[1];
    common[46] = s.lightbar[2];
}

/// Construye el Output Report USB `0x02` (48 bytes).
pub fn build_usb_report(s: &OutputState, buf: &mut [u8; USB_OUTPUT_LEN]) {
    buf.fill(0);
    buf[0] = USB_OUTPUT_REPORT_ID;
    let common: &mut [u8; COMMON_LEN] = (&mut buf[1..1 + COMMON_LEN]).try_into().unwrap();
    fill_output_common(common, s);
}

/// CRC-32 de un reporte BT (`0xA2` + `buf[0..74]`) escrito en `buf[74..78]` (LE).
pub fn write_bt_crc(buf: &mut [u8; BT_OUTPUT_LEN]) {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&[BT_CRC_HEADER]);
    hasher.update(&buf[0..74]);
    let crc = hasher.finalize();
    buf[74..78].copy_from_slice(&crc.to_le_bytes());
}

/// Construye el Output Report BT `0x31` (78 bytes) con `seq_tag`, `DS_OUTPUT_TAG`,
/// bloque común en `+2` y CRC-32. `seq` se usa módulo 16.
pub fn build_bt_report(s: &OutputState, seq: u8, buf: &mut [u8; BT_OUTPUT_LEN]) {
    buf.fill(0);
    buf[0] = BT_OUTPUT_REPORT_ID;
    buf[1] = (seq & 0x0F) << 4;
    buf[2] = DS_OUTPUT_TAG;
    let common: &mut [u8; COMMON_LEN] = (&mut buf[3..3 + COMMON_LEN]).try_into().unwrap();
    fill_output_common(common, s);
    write_bt_crc(buf);
}

/// Decide cuándo enviar: solo ante cambios y con tope de ~60 Hz.
/// Sin asignaciones; apto para el hot loop.
#[derive(Debug, Clone, Copy)]
pub struct OutputLimiter {
    last_sent: Option<OutputState>,
    last_time: Option<Instant>,
}

impl OutputLimiter {
    pub const fn new() -> Self {
        Self { last_sent: None, last_time: None }
    }

    /// Devuelve `true` si hay que enviar `desired` ahora (y lo registra como enviado).
    pub fn should_send(&mut self, desired: &OutputState, now: Instant) -> bool {
        if self.last_sent.as_ref() == Some(desired) {
            return false;
        }
        if let Some(t) = self.last_time {
            if now.saturating_duration_since(t) < MIN_OUTPUT_INTERVAL {
                return false;
            }
        }
        self.last_sent = Some(*desired);
        self.last_time = Some(now);
        true
    }

    /// Fuerza reenvío (p. ej. tras reconexión).
    pub fn invalidate(&mut self) {
        self.last_sent = None;
    }
}

impl Default for OutputLimiter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> OutputState {
        OutputState { lightbar: [10, 20, 30], player_leds: 0x04, rumble_right: 0x55, rumble_left: 0xAA }
    }

    /// CRC-32 bit a bit independiente de `crc32fast` (poly reflejado 0xEDB88320).
    fn crc32_ref(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    #[test]
    fn usb_offsets() {
        let mut b = [0u8; USB_OUTPUT_LEN];
        build_usb_report(&sample(), &mut b);
        assert_eq!(b[0], 0x02);
        assert_eq!(b[1], 0x03);
        assert_eq!(b[2], 0x14);
        assert_eq!(b[3], 0x55);
        assert_eq!(b[4], 0xAA);
        assert_eq!(b[39], 0x02);
        assert_eq!(b[42], 0x02);
        assert_eq!(b[44], 0x04);
        assert_eq!(&b[45..48], &[10, 20, 30]);
    }

    #[test]
    fn bt_offsets_plus_two_and_tag() {
        let mut b = [0u8; BT_OUTPUT_LEN];
        build_bt_report(&sample(), 5, &mut b);
        assert_eq!(b[0], 0x31);
        assert_eq!(b[1], 0x50);
        assert_eq!(b[2], DS_OUTPUT_TAG);
        assert_eq!(b[3], 0x03);
        assert_eq!(b[4], 0x14);
        assert_eq!(b[5], 0x55);
        assert_eq!(b[6], 0xAA);
        assert_eq!(b[41], 0x02);
        assert_eq!(b[44], 0x02);
        assert_eq!(b[46], 0x04);
        assert_eq!(&b[47..50], &[10, 20, 30]);
    }

    #[test]
    fn bt_seq_wraps_modulo_16() {
        let mut b = [0u8; BT_OUTPUT_LEN];
        build_bt_report(&sample(), 17, &mut b);
        assert_eq!(b[1], 0x10);
    }

    #[test]
    fn bt_crc_matches_reference() {
        let mut b = [0u8; BT_OUTPUT_LEN];
        build_bt_report(&sample(), 3, &mut b);
        let mut data = [0u8; 75];
        data[0] = 0xA2;
        data[1..75].copy_from_slice(&b[0..74]);
        let expected = crc32_ref(&data);
        assert_eq!(&b[74..78], &expected.to_le_bytes());
    }

    #[test]
    fn usb_and_bt_common_blocks_identical() {
        let mut u = [0u8; USB_OUTPUT_LEN];
        let mut t = [0u8; BT_OUTPUT_LEN];
        build_usb_report(&sample(), &mut u);
        build_bt_report(&sample(), 0, &mut t);
        assert_eq!(&u[1..48], &t[3..50]);
    }

    #[test]
    fn limiter_only_on_change_and_rate_limited() {
        let mut l = OutputLimiter::new();
        let t0 = Instant::now();
        let a = sample();
        assert!(l.should_send(&a, t0));
        assert!(!l.should_send(&a, t0 + Duration::from_millis(100))); // sin cambios
        let mut b = a;
        b.rumble_left = 1;
        assert!(!l.should_send(&b, t0 + Duration::from_millis(5))); // demasiado pronto
        assert!(l.should_send(&b, t0 + Duration::from_millis(20)));
    }
}

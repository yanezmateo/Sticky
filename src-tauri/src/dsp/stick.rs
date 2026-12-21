//! Pipeline DSP anti-drift de sticks (Sección 6, Pasos 1-5). Zero-alloc, sin I/O.
//!
//! Convención interna: `+X` derecha, `+Y` abajo (igual que HID). Salida en `[-1, 1]`.
//! La inversión de Y para XInput se hace en `output/vigem.rs` (Fase 3).

use crate::profiles::schema::{DeadzoneMode, StickConfig};

/// Estado del filtro anti-jitter (uno por stick).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StickFilterState {
    pub prev_x: f32,
    pub prev_y: f32,
}

impl StickFilterState {
    #[inline]
    pub fn reset(&mut self) {
        self.prev_x = 0.0;
        self.prev_y = 0.0;
    }
}

/// Paso 1: normalización `u8 -> [-1, 1]`.
#[inline]
pub fn normalize(raw: u8) -> f32 {
    (raw as f32 - 127.5) / 127.5
}

#[inline]
fn rescale_axis(n: f32, c: f32, min: f32, max: f32) -> f32 {
    let s = if n >= c {
        (n - c) / (max - c).max(0.2)
    } else {
        (n - c) / (c - min).max(0.2)
    };
    s.clamp(-1.0, 1.0)
}

/// Pipeline completo para un stick.
pub fn process_stick(
    raw_x: u8,
    raw_y: u8,
    cfg: &StickConfig,
    state: &mut StickFilterState,
    dt: f32,
) -> (f32, f32) {
    // Paso 1
    let nx = normalize(raw_x);
    let ny = normalize(raw_y);

    // Paso 2: offset + re-escalado asimétrico
    let sx = rescale_axis(nx, cfg.center_x, cfg.min_x, cfg.max_x);
    let sy = rescale_axis(ny, cfg.center_y, cfg.min_y, cfg.max_y);

    // Paso 3: deadzone interior + exterior
    let outer = cfg.outer_deadzone.clamp(0.5, 1.0);
    let r = (sx * sx + sy * sy).sqrt();
    let (mut ox, mut oy);
    match cfg.deadzone_mode {
        DeadzoneMode::Radial => {
            let dz = cfg.deadzone_x;
            if r <= dz || r <= 0.0 {
                state.reset();
                return (0.0, 0.0);
            }
            let norm_r = ((r - dz) / (outer - dz).max(0.001)).clamp(0.0, 1.0);
            let scale = norm_r / r;
            ox = sx * scale;
            oy = sy * scale;
        }
        DeadzoneMode::Elliptical => {
            let dz_x = cfg.deadzone_x.max(0.0001);
            let dz_y = cfg.deadzone_y.max(0.0001);
            let ux = sx / dz_x;
            let uy = sy / dz_y;
            let e = (ux * ux + uy * uy).sqrt();
            if e <= 1.0 || r <= 0.0 {
                state.reset();
                return (0.0, 0.0);
            }
            let dir_x = sx / r;
            let dir_y = sy / r;
            let a = dir_x / dz_x;
            let b = dir_y / dz_y;
            let dz_at_angle = 1.0 / (a * a + b * b).sqrt();
            let norm_r =
                ((r - dz_at_angle) / (outer - dz_at_angle).max(0.001)).clamp(0.0, 1.0);
            ox = dir_x * norm_r;
            oy = dir_y * norm_r;
        }
    }

    // Paso 4: anti-jitter condicional, invariante a la frecuencia
    if cfg.jitter_filter_enabled {
        let dt_clamped = dt.clamp(0.0005, 0.05);
        let step_scale = dt_clamped / 0.004;
        let delta = (ox - state.prev_x).hypot(oy - state.prev_y);
        if (delta / step_scale) < cfg.jitter_threshold && ox.hypot(oy) < 0.35 {
            let base_alpha = cfg.jitter_alpha.clamp(0.05, 1.0);
            let alpha = 1.0 - (1.0 - base_alpha).powf(step_scale);
            ox = state.prev_x + alpha * (ox - state.prev_x);
            oy = state.prev_y + alpha * (oy - state.prev_y);
        }
        state.prev_x = ox;
        state.prev_y = oy;
    }
    // Snap-to-zero para evitar valores fantasma
    if ox.hypot(oy) < 0.002 {
        return (0.0, 0.0);
    }

    // Paso 5: curva de respuesta + anti-deadzone
    let rr = ox.hypot(oy).clamp(0.0, 1.0);
    if rr == 0.0 {
        return (0.0, 0.0);
    }
    let curved = rr.powf(cfg.response_gamma);
    let final_r = if cfg.anti_deadzone > 0.0 {
        cfg.anti_deadzone + curved * (1.0 - cfg.anti_deadzone)
    } else {
        curved
    };
    let factor = final_r / rr;
    (ox * factor, oy * factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> StickConfig {
        StickConfig { deadzone_x: 0.0, deadzone_y: 0.0, ..StickConfig::default() }
    }

    fn run(raw_x: u8, raw_y: u8, cfg: &StickConfig) -> (f32, f32) {
        let mut st = StickFilterState::default();
        process_stick(raw_x, raw_y, cfg, &mut st, 0.004)
    }

    #[test]
    fn static_offset_plus_10_is_cancelled() {
        let mut cfg = base();
        cfg.center_x = normalize(137);
        cfg.center_y = normalize(137);
        assert_eq!(run(137, 137, &cfg), (0.0, 0.0));
    }

    #[test]
    fn static_offset_minus_5_is_cancelled() {
        let mut cfg = base();
        cfg.center_x = normalize(122);
        cfg.center_y = normalize(122);
        assert_eq!(run(122, 122, &cfg), (0.0, 0.0));
    }

    #[test]
    fn offset_with_deadzone_swallows_residual_noise() {
        let mut cfg = base();
        cfg.center_x = normalize(137);
        cfg.center_y = normalize(137);
        cfg.deadzone_x = 0.05;
        assert_eq!(run(139, 137, &cfg).0, 0.0);
        assert_eq!(run(135, 137, &cfg).0, 0.0);
    }

    #[test]
    fn asymmetric_rescale_reaches_full_range() {
        let mut cfg = base();
        cfg.center_x = 0.12;
        let (xr, _) = run(255, 128, &cfg);
        let (xl, _) = run(0, 128, &cfg);
        assert!((xr - 1.0).abs() < 1e-3, "xr={xr}");
        assert!((xl + 1.0).abs() < 1e-3, "xl={xl}");
    }

    #[test]
    fn asymmetric_rescale_uses_calibrated_limits() {
        let mut cfg = base();
        cfg.min_x = -0.9;
        cfg.max_x = 0.8;
        // normalize(230) = 0.804 -> alcanza 1.0
        let (x, _) = run(230, 128, &cfg);
        assert!(x > 0.99, "x={x}");
    }

    #[test]
    fn radial_deadzone_is_continuous_at_edge() {
        let mut cfg = base();
        cfg.deadzone_x = 0.2;
        let mut prev = 0.0f32;
        for raw in 128u16..=255 {
            // y=127/128 aporta ruido ~0.004 que no afecta lo medido
            let (x, _) = run(raw as u8, 128, &cfg);
            assert!(x - prev < 0.02, "salto en raw {raw}: {prev} -> {x}");
            assert!(x >= prev - 1e-6);
            prev = x;
        }
        assert!((prev - 1.0).abs() < 1e-3);
    }

    #[test]
    fn radial_deadzone_zero_inside_and_starts_at_zero() {
        let mut cfg = base();
        cfg.deadzone_x = 0.2;
        assert_eq!(run(128 + 25, 128, &cfg), (0.0, 0.0)); // ~0.196 <= 0.2
        let (x, _) = run(128 + 27, 128, &cfg); // ~0.212 -> ~0.015
        assert!(x > 0.0 && x < 0.03, "x={x}");
    }

    #[test]
    fn elliptical_deadzone_is_continuous_and_asymmetric() {
        let mut cfg = base();
        cfg.deadzone_mode = DeadzoneMode::Elliptical;
        cfg.deadzone_x = 0.03;
        cfg.deadzone_y = 0.14;
        // Y=0.108 dentro de dz_y=0.14
        assert_eq!(run(128, 128 + 13, &cfg), (0.0, 0.0));
        // X=0.063 fuera de dz_x=0.03
        let (x, _) = run(128 + 8, 128, &cfg);
        assert!(x > 0.0, "x={x}");
        let mut prev = 0.0f32;
        for raw in 128u16..=255 {
            let (_, y) = run(128, raw as u8, &cfg);
            assert!(y - prev < 0.02, "salto en raw {raw}: {prev} -> {y}");
            prev = y;
        }
        assert!((prev - 1.0).abs() < 1e-3);
    }

    #[test]
    fn deadzone_resets_filter_state() {
        let mut cfg = base();
        cfg.deadzone_x = 0.1;
        cfg.jitter_filter_enabled = true;
        let mut st = StickFilterState { prev_x: 0.3, prev_y: -0.2 };
        let out = process_stick(128, 128, &cfg, &mut st, 0.004);
        assert_eq!(out, (0.0, 0.0));
        assert_eq!(st, StickFilterState::default());

        let mut cfg2 = cfg;
        cfg2.deadzone_mode = DeadzoneMode::Elliptical;
        cfg2.deadzone_y = 0.1;
        let mut st = StickFilterState { prev_x: 0.3, prev_y: -0.2 };
        process_stick(128, 128, &cfg2, &mut st, 0.004);
        assert_eq!(st, StickFilterState::default());
    }

    #[test]
    fn jitter_filter_is_frequency_invariant_250_vs_500hz() {
        let mut cfg = base();
        cfg.jitter_filter_enabled = true;
        cfg.jitter_alpha = 0.25;
        cfg.jitter_threshold = 1.0;
        let mut s250 = StickFilterState::default();
        let mut s500 = StickFilterState::default();
        let mut o250 = (0.0, 0.0);
        let mut o500 = (0.0, 0.0);
        // Mismo tiempo simulado: 5 pasos a 4 ms vs 10 pasos a 2 ms
        for _ in 0..5 {
            o250 = process_stick(140, 140, &cfg, &mut s250, 0.004);
        }
        for _ in 0..10 {
            o500 = process_stick(140, 140, &cfg, &mut s500, 0.002);
        }
        assert!((o250.0 - o500.0).abs() < 1e-4, "{o250:?} vs {o500:?}");
        assert!((o250.1 - o500.1).abs() < 1e-4, "{o250:?} vs {o500:?}");
        let unfiltered = run(140, 140, &base());
        assert!(o250.0 < unfiltered.0, "el filtro debe suavizar");
    }

    #[test]
    fn jitter_filter_does_not_lag_fast_flicks() {
        let mut cfg = base();
        cfg.jitter_filter_enabled = true;
        let mut st = StickFilterState::default();
        let (x, _) = process_stick(255, 128, &cfg, &mut st, 0.004);
        assert!((x - 1.0).abs() < 1e-3, "x={x}");
    }

    #[test]
    fn response_gamma_curve() {
        let mut cfg = base();
        cfg.response_gamma = 2.0;
        let (x, _) = run(192, 128, &cfg);
        let n = normalize(192);
        assert!((x - n.powf(2.0)).abs() < 2e-3, "x={x}");
        cfg.response_gamma = 1.0;
        let (x, _) = run(192, 128, &cfg);
        assert!((x - n).abs() < 2e-3);
    }

    #[test]
    fn anti_deadzone_offsets_output() {
        let mut cfg = base();
        cfg.anti_deadzone = 0.2;
        let (x, _) = run(192, 128, &cfg);
        let expected = 0.2 + normalize(192) * 0.8;
        assert!((x - expected).abs() < 2e-3, "x={x} expected={expected}");
        let (x, _) = run(255, 128, &cfg);
        assert!((x - 1.0).abs() < 1e-3);
        let mut cfg2 = cfg;
        cfg2.deadzone_x = 0.05;
        assert_eq!(run(128, 128, &cfg2), (0.0, 0.0));
    }

    #[test]
    fn outer_deadzone_saturates_early() {
        let mut cfg = base();
        cfg.outer_deadzone = 0.8;
        let (x, _) = run(128 + 102, 128, &cfg);
        assert!((x - 1.0).abs() < 0.02, "x={x}");
    }

    #[test]
    fn output_never_exceeds_unit_circle() {
        let cfg = StickConfig::default();
        for rx in (0..=255u16).step_by(15) {
            for ry in (0..=255u16).step_by(15) {
                let (x, y) = run(rx as u8, ry as u8, &cfg);
                assert!(x.hypot(y) <= 1.0 + 1e-4, "({rx},{ry}) -> ({x},{y})");
            }
        }
    }
}

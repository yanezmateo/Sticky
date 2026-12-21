//! Analizador de calibración (Sección 7). Corre fuera del hot loop.
//!
//! Entradas: muestras normalizadas `(x, y)` en `[-1, 1]` (convención HID: +Y abajo).

use serde::{Deserialize, Serialize};

use crate::profiles::schema::DeadzoneMode;

pub const SECTORS: usize = 36;

/// Paso 1 — Reposo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct RestResult {
    pub cx: f32,
    pub cy: f32,
    pub std_x: f32,
    pub std_y: f32,
    pub noise_x: f32,
    pub noise_y: f32,
}

/// Paso 2 — Histéresis (máximo por eje sobre 4 direcciones).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct HysteresisResult {
    pub hyst_x: f32,
    pub hyst_y: f32,
}

/// Paso 3 — Circularidad y rango.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CircularityResult {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub circularity_error_pct: f32,
    pub sectors_visited: u8,
    /// Radio máximo por sector de 10° (len == `SECTORS`).
    pub r_max: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickHealth {
    Healthy,
    Mild,
    Moderate,
    Severe,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StickDiagnosis {
    pub recommended_dz_x: f32,
    pub recommended_dz_y: f32,
    pub suggested_mode: DeadzoneMode,
    pub worst: f32,
    pub health: StickHealth,
}

/// Paso 1: centro promedio, desviación estándar y ruido pico.
/// Con 0 muestras devuelve `RestResult::default()`.
pub fn analyze_rest(samples: &[(f32, f32)]) -> RestResult {
    if samples.is_empty() {
        return RestResult::default();
    }
    let n = samples.len() as f32;
    let (sum_x, sum_y) = samples.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0, a.1 + s.1));
    let (cx, cy) = (sum_x / n, sum_y / n);
    let (mut var_x, mut var_y, mut noise_x, mut noise_y) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for &(x, y) in samples {
        let (dx, dy) = (x - cx, y - cy);
        var_x += dx * dx;
        var_y += dy * dy;
        noise_x = noise_x.max(dx.abs());
        noise_y = noise_y.max(dy.abs());
    }
    RestResult {
        cx,
        cy,
        std_x: (var_x / n).sqrt(),
        std_y: (var_y / n).sqrt(),
        noise_x,
        noise_y,
    }
}

/// ¿El stick está "cerca del centro" tras soltarlo? (`|x-cx| < 0.35 && |y-cy| < 0.35`)
#[inline]
pub fn is_near_center(x: f32, y: f32, rest: &RestResult) -> bool {
    (x - rest.cx).abs() < 0.35 && (y - rest.cy).abs() < 0.35
}

/// Centro residual medio de una dirección (muestras de los últimos 400 ms estabilizados).
pub fn residual_center(samples: &[(f32, f32)]) -> Option<(f32, f32)> {
    if samples.is_empty() {
        return None;
    }
    let n = samples.len() as f32;
    let (sx, sy) = samples.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0, a.1 + s.1));
    Some((sx / n, sy / n))
}

/// Paso 2: `hyst = max_d |residual_d - c|` por eje. Acepta cualquier nº de direcciones (normalmente 4).
pub fn analyze_hysteresis(rest: &RestResult, residuals: &[(f32, f32)]) -> HysteresisResult {
    let mut h = HysteresisResult::default();
    for &(rx, ry) in residuals {
        h.hyst_x = h.hyst_x.max((rx - rest.cx).abs());
        h.hyst_y = h.hyst_y.max((ry - rest.cy).abs());
    }
    h
}

/// Paso 3: límites extremos y error de circularidad (36 sectores de 10°).
pub fn analyze_circularity(samples: &[(f32, f32)]) -> CircularityResult {
    let mut r_max = [0.0f32; SECTORS];
    if samples.is_empty() {
        return CircularityResult {
            min_x: 0.0,
            max_x: 0.0,
            min_y: 0.0,
            max_y: 0.0,
            circularity_error_pct: 100.0,
            sectors_visited: 0,
            r_max: r_max.to_vec(),
        };
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
    );
    let mut visited = [false; SECTORS];
    for &(x, y) in samples {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        let r = x.hypot(y);
        if r > 0.7 {
            let mut deg = y.atan2(x).to_degrees();
            if deg < 0.0 {
                deg += 360.0;
            }
            let k = ((deg / 10.0) as usize).min(SECTORS - 1);
            visited[k] = true;
            if r > r_max[k] {
                r_max[k] = r;
            }
        }
    }
    let mut count = 0u8;
    let mut err_sum = 0.0f32;
    for k in 0..SECTORS {
        if visited[k] {
            count += 1;
            err_sum += (r_max[k] - 1.0).abs();
        }
    }
    // Sin sectores visitados no hay datos: error máximo reportado (100 %).
    let pct = if count == 0 { 100.0 } else { err_sum / count as f32 * 100.0 };
    CircularityResult {
        min_x,
        max_x,
        min_y,
        max_y,
        circularity_error_pct: pct,
        sectors_visited: count,
        r_max: r_max.to_vec(),
    }
}

/// Recomendación automática de deadzone y clasificación de salud.
pub fn diagnose(rest: &RestResult, hyst: &HysteresisResult) -> StickDiagnosis {
    let recommended_dz_x = (rest.noise_x.max(hyst.hyst_x) * 1.25 + 0.015).clamp(0.02, 0.45);
    let recommended_dz_y = (rest.noise_y.max(hyst.hyst_y) * 1.25 + 0.015).clamp(0.02, 0.45);
    let suggested_mode = if (recommended_dz_x - recommended_dz_y).abs() > 0.03 {
        DeadzoneMode::Elliptical
    } else {
        DeadzoneMode::Radial
    };
    let worst = rest
        .cx
        .abs()
        .max(rest.cy.abs())
        .max(rest.noise_x.max(rest.noise_y))
        .max(hyst.hyst_x.max(hyst.hyst_y));
    StickDiagnosis {
        recommended_dz_x,
        recommended_dz_y,
        suggested_mode,
        worst,
        health: classify_health(worst),
    }
}

pub fn classify_health(worst: f32) -> StickHealth {
    if worst < 0.05 {
        StickHealth::Healthy
    } else if worst < 0.12 {
        StickHealth::Mild
    } else if worst < 0.25 {
        StickHealth::Moderate
    } else {
        StickHealth::Severe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_center_std_and_noise() {
        let s = [(0.10, -0.05), (0.12, -0.05), (0.08, -0.05), (0.10, -0.05)];
        let r = analyze_rest(&s);
        assert!((r.cx - 0.10).abs() < 1e-6);
        assert!((r.cy + 0.05).abs() < 1e-6);
        assert!((r.noise_x - 0.02).abs() < 1e-6);
        assert!(r.noise_y.abs() < 1e-6);
        assert!(r.std_x > 0.0 && r.std_y.abs() < 1e-6);
    }

    #[test]
    fn rest_empty_is_default() {
        assert_eq!(analyze_rest(&[]), RestResult::default());
    }

    #[test]
    fn near_center_check() {
        let rest = RestResult { cx: 0.1, cy: 0.0, ..Default::default() };
        assert!(is_near_center(0.2, 0.2, &rest));
        assert!(!is_near_center(0.5, 0.0, &rest));
    }

    #[test]
    fn hysteresis_is_max_over_directions() {
        let rest = RestResult { cx: 0.0, cy: 0.0, ..Default::default() };
        let res = [(0.01, 0.02), (-0.04, 0.0), (0.0, -0.06), (0.02, 0.01)];
        let h = analyze_hysteresis(&rest, &res);
        assert!((h.hyst_x - 0.04).abs() < 1e-6);
        assert!((h.hyst_y - 0.06).abs() < 1e-6);
    }

    #[test]
    fn residual_center_is_mean() {
        let (x, y) = residual_center(&[(0.0, 0.2), (0.2, 0.0)]).unwrap();
        assert!((x - 0.1).abs() < 1e-6 && (y - 0.1).abs() < 1e-6);
        assert!(residual_center(&[]).is_none());
    }

    fn circle(radius: f32) -> Vec<(f32, f32)> {
        (0..360)
            .map(|d| {
                let a = (d as f32 + 0.5).to_radians();
                (radius * a.cos(), radius * a.sin())
            })
            .collect()
    }

    #[test]
    fn perfect_circle_has_zero_error_and_full_range() {
        let c = analyze_circularity(&circle(1.0));
        assert_eq!(c.sectors_visited, 36);
        assert!(c.circularity_error_pct < 0.5, "{}", c.circularity_error_pct);
        assert!(c.max_x > 0.99 && c.min_x < -0.99 && c.max_y > 0.99 && c.min_y < -0.99);
    }

    #[test]
    fn undersized_circle_reports_error() {
        // radio 0.85 -> error ~15 %
        let c = analyze_circularity(&circle(0.85));
        assert!((c.circularity_error_pct - 15.0).abs() < 1.0, "{}", c.circularity_error_pct);
    }

    #[test]
    fn circularity_ignores_inner_samples_and_handles_no_data() {
        let c = analyze_circularity(&circle(0.5));
        assert_eq!(c.sectors_visited, 0);
        assert_eq!(c.circularity_error_pct, 100.0);
        let c = analyze_circularity(&[]);
        assert_eq!(c.sectors_visited, 0);
    }

    #[test]
    fn circularity_single_sided_range_does_not_clamp_to_zero() {
        let c = analyze_circularity(&[(0.05, -0.02), (0.06, -0.03)]);
        assert!((c.min_x - 0.05).abs() < 1e-6);
        assert!((c.max_x - 0.06).abs() < 1e-6);
        assert!((c.min_y + 0.03).abs() < 1e-6);
        assert!((c.max_y + 0.02).abs() < 1e-6);
        assert_eq!(c.sectors_visited, 0);
        assert_eq!(c.circularity_error_pct, 100.0);
    }

    #[test]
    fn partial_arc_counts_only_visited_sectors() {
        let arc: Vec<_> = circle(1.0).into_iter().take(90).collect(); // 0..90° = 9 sectores
        let c = analyze_circularity(&arc);
        assert_eq!(c.sectors_visited, 9);
    }

    #[test]
    fn recommended_dz_formula_and_clamps() {
        let rest = RestResult { noise_x: 0.04, noise_y: 0.10, ..Default::default() };
        let hyst = HysteresisResult { hyst_x: 0.02, hyst_y: 0.05 };
        let d = diagnose(&rest, &hyst);
        assert!((d.recommended_dz_x - (0.04 * 1.25 + 0.015)).abs() < 1e-6); // 0.065
        assert!((d.recommended_dz_y - (0.10 * 1.25 + 0.015)).abs() < 1e-6); // 0.14
        assert_eq!(d.suggested_mode, DeadzoneMode::Elliptical);

        // mínimo 0.02 / máximo 0.45
        let d = diagnose(&RestResult::default(), &HysteresisResult::default());
        assert!((d.recommended_dz_x - 0.02).abs() < 1e-6);
        let big = RestResult { noise_x: 0.9, noise_y: 0.9, ..Default::default() };
        let d = diagnose(&big, &HysteresisResult::default());
        assert!((d.recommended_dz_x - 0.45).abs() < 1e-6);
    }

    #[test]
    fn radial_suggested_when_axes_similar() {
        let rest = RestResult { noise_x: 0.05, noise_y: 0.06, ..Default::default() };
        let d = diagnose(&rest, &HysteresisResult::default());
        assert_eq!(d.suggested_mode, DeadzoneMode::Radial);
    }

    #[test]
    fn health_classification_thresholds() {
        assert_eq!(classify_health(0.0), StickHealth::Healthy);
        assert_eq!(classify_health(0.049), StickHealth::Healthy);
        assert_eq!(classify_health(0.05), StickHealth::Mild);
        assert_eq!(classify_health(0.119), StickHealth::Mild);
        assert_eq!(classify_health(0.12), StickHealth::Moderate);
        assert_eq!(classify_health(0.249), StickHealth::Moderate);
        assert_eq!(classify_health(0.25), StickHealth::Severe);
    }

    #[test]
    fn worst_includes_center_offset() {
        let rest = RestResult { cx: -0.30, cy: 0.0, noise_x: 0.01, noise_y: 0.01, ..Default::default() };
        let d = diagnose(&rest, &HysteresisResult::default());
        assert!((d.worst - 0.30).abs() < 1e-6);
        assert_eq!(d.health, StickHealth::Severe);
    }

    #[test]
    fn full_flow_example() {
        // Drift vertical: centro y=0.14, ruido 0.01
        let rest_samples: Vec<_> = (0..100).map(|i| (0.0, 0.14 + if i % 2 == 0 { 0.01 } else { -0.01 })).collect();
        let rest = analyze_rest(&rest_samples);
        let hyst = analyze_hysteresis(&rest, &[(0.0, 0.16), (0.0, 0.13), (0.01, 0.14), (0.0, 0.15)]);
        let d = diagnose(&rest, &hyst);
        assert_eq!(d.health, StickHealth::Moderate);
    }
}

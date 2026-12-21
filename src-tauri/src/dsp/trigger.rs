//! Hair-trigger en L2/R2 (Sección 6, Paso 6). Zero-alloc.

use crate::profiles::schema::TriggerConfig;

/// Procesa un gatillo crudo. Devuelve `(valor_u8, digital_activo)`;
/// `digital_activo` es `true` cuando la salida es > 0.
#[inline]
pub fn process_trigger(raw: u8, cfg: &TriggerConfig) -> (u8, bool) {
    let t = raw as f32 / 255.0;
    let min_t = cfg.min_threshold;
    let out = if cfg.hair_trigger_digital {
        if t >= min_t {
            1.0
        } else {
            0.0
        }
    } else {
        let span = (cfg.max_threshold - min_t).max(0.05);
        ((t - min_t) / span).clamp(0.0, 1.0)
    };
    ((out * 255.0).round() as u8, out > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(min: f32, max: f32, digital: bool) -> TriggerConfig {
        TriggerConfig { min_threshold: min, max_threshold: max, hair_trigger_digital: digital }
    }

    #[test]
    fn digital_mode_is_binary() {
        let c = cfg(0.05, 0.40, true);
        assert_eq!(process_trigger(0, &c), (0, false));
        assert_eq!(process_trigger(12, &c), (0, false)); // 0.047 < 0.05
        assert_eq!(process_trigger(13, &c), (255, true)); // 0.051
        assert_eq!(process_trigger(255, &c), (255, true));
    }

    #[test]
    fn analog_mode_rescales_between_thresholds() {
        let c = cfg(0.05, 0.40, false);
        assert_eq!(process_trigger(0, &c), (0, false));
        assert!(!process_trigger(10, &c).1); // 0.039 < min
        // t = 0.225 -> (0.225-0.05)/0.35 = 0.5
        let (v, d) = process_trigger(57, &c); // 57/255 = 0.2235
        assert!((v as i32 - 127).abs() <= 3, "v={v}");
        assert!(d);
        assert_eq!(process_trigger(200, &c), (255, true));
    }

    #[test]
    fn analog_span_has_minimum_width() {
        let c = cfg(0.5, 0.5, false);
        assert_eq!(process_trigger(255, &c).0, 255);
        assert_eq!(process_trigger(100, &c), (0, false));
    }

    #[test]
    fn default_config_is_nearly_linear() {
        let c = TriggerConfig::default();
        assert_eq!(process_trigger(255, &c), (255, true));
        assert_eq!(process_trigger(0, &c), (0, false));
    }
}

//! Motor de macros no bloqueante y zero-alloc (Sección 8).
//!
//! Soporta los 3 modos de la spec:
//! - `MacroMode::Sequence`: pasos temporizados con `Instant` (sin `thread::sleep`).
//! - `MacroMode::Turbo { hz }`: rapid-fire `5..=30 Hz` mientras se mantiene pulsado.
//! - `MacroMode::Toggle`: alterna estado retenido en cada flanco de subida.
//!
//! `reset()` libera de forma garantizada todas las teclas/botones de mouse retenidos
//! usando el estado guardado en cada slot (no depende de que el perfil antiguo siga activo).

use std::time::{Duration, Instant};

use crate::output::sendinput::{KbmEvent, KbmEventQueue};
use crate::output::vigem::btn_bit;
use crate::profiles::schema::{
    CompiledBind, CompiledMacro, CompiledMacroTarget, InputButton, MacroAction, MacroMode,
};

/// Máximo de teclas simultáneas retenidas por una misma secuencia activa.
const MAX_SEQ_HELD_KEYS: usize = 16;

#[derive(Debug, Clone, Copy)]
struct MacroSlot {
    was_pressed: bool,
    // Turbo
    turbo_active: bool,
    turbo_is_down: bool,
    turbo_next_at: Option<Instant>,
    turbo_target: Option<CompiledMacroTarget>,
    // Toggle
    toggle_on: bool,
    toggle_target: Option<CompiledMacroTarget>,
    // Sequence
    seq_running: bool,
    seq_macro_index: usize,
    seq_step_index: usize,
    seq_next_at: Option<Instant>,
    seq_held_buttons: u32,
    seq_held_keys: [(u16, bool); MAX_SEQ_HELD_KEYS],
    seq_held_keys_len: usize,
}

impl MacroSlot {
    const fn new() -> Self {
        Self {
            was_pressed: false,
            turbo_active: false,
            turbo_is_down: false,
            turbo_next_at: None,
            turbo_target: None,
            toggle_on: false,
            toggle_target: None,
            seq_running: false,
            seq_macro_index: 0,
            seq_step_index: 0,
            seq_next_at: None,
            seq_held_buttons: 0,
            seq_held_keys: [(0, false); MAX_SEQ_HELD_KEYS],
            seq_held_keys_len: 0,
        }
    }

    #[inline]
    fn track_seq_key(&mut self, scan_code: u16, extended: bool) {
        let mut i = 0usize;
        while i < self.seq_held_keys_len {
            if self.seq_held_keys[i] == (scan_code, extended) {
                return;
            }
            i += 1;
        }
        if self.seq_held_keys_len < MAX_SEQ_HELD_KEYS {
            self.seq_held_keys[self.seq_held_keys_len] = (scan_code, extended);
            self.seq_held_keys_len += 1;
        }
    }

    #[inline]
    fn untrack_seq_key(&mut self, scan_code: u16, extended: bool) {
        let mut i = 0usize;
        while i < self.seq_held_keys_len {
            if self.seq_held_keys[i] == (scan_code, extended) {
                self.seq_held_keys_len -= 1;
                self.seq_held_keys[i] = self.seq_held_keys[self.seq_held_keys_len];
                return;
            }
            i += 1;
        }
    }

    #[inline]
    fn release_seq_kbm(&mut self, out: &mut KbmEventQueue) {
        let mut i = 0usize;
        while i < self.seq_held_keys_len {
            let (scan_code, extended) = self.seq_held_keys[i];
            let _ = out.push(KbmEvent::KeyUp {
                scan_code,
                extended,
            });
            i += 1;
        }
        self.seq_held_keys_len = 0;
        self.seq_held_buttons = 0;
    }

    #[inline]
    fn reset_slot(&mut self, out: &mut KbmEventQueue) {
        if self.turbo_is_down {
            if let Some(target) = self.turbo_target {
                emit_target_up(target, out);
            }
        }
        self.turbo_active = false;
        self.turbo_is_down = false;
        self.turbo_next_at = None;
        self.turbo_target = None;

        if self.toggle_on {
            if let Some(target) = self.toggle_target {
                emit_target_up(target, out);
            }
        }
        self.toggle_on = false;
        self.toggle_target = None;

        self.release_seq_kbm(out);
        self.seq_running = false;
        self.seq_macro_index = 0;
        self.seq_step_index = 0;
        self.seq_next_at = None;
        self.was_pressed = false;
    }
}

#[inline]
fn emit_target_down(target: CompiledMacroTarget, out: &mut KbmEventQueue) {
    match target {
        CompiledMacroTarget::Gamepad(_) => {}
        CompiledMacroTarget::Key {
            scan_code,
            extended,
        } => {
            let _ = out.push(KbmEvent::KeyDown {
                scan_code,
                extended,
            });
        }
        CompiledMacroTarget::Mouse(btn) => {
            let _ = out.push(KbmEvent::MouseDown(btn));
        }
    }
}

#[inline]
fn emit_target_up(target: CompiledMacroTarget, out: &mut KbmEventQueue) {
    match target {
        CompiledMacroTarget::Gamepad(_) => {}
        CompiledMacroTarget::Key {
            scan_code,
            extended,
        } => {
            let _ = out.push(KbmEvent::KeyUp {
                scan_code,
                extended,
            });
        }
        CompiledMacroTarget::Mouse(btn) => {
            let _ = out.push(KbmEvent::MouseUp(btn));
        }
    }
}

/// Aplica un botón virtual manteniendo coherencia analógica/digital en `L2Click`/`R2Click`.
#[inline]
fn apply_gamepad_button(
    btn: InputButton,
    out_buttons: &mut u32,
    out_l2: &mut u8,
    out_r2: &mut u8,
) {
    *out_buttons |= btn_bit(btn);
    if btn == InputButton::L2Click {
        *out_l2 = 255;
    } else if btn == InputButton::R2Click {
        *out_r2 = 255;
    }
}

/// Aplica una máscara de botones virtuales manteniendo coherencia en `L2Click`/`R2Click`.
#[inline]
fn apply_gamepad_mask(mask: u32, out_buttons: &mut u32, out_l2: &mut u8, out_r2: &mut u8) {
    if mask == 0 {
        return;
    }
    *out_buttons |= mask;
    if (mask & btn_bit(InputButton::L2Click)) != 0 {
        *out_l2 = 255;
    }
    if (mask & btn_bit(InputButton::R2Click)) != 0 {
        *out_r2 = 255;
    }
}

/// Motor de macros de tamaño fijo (zero-alloc en `tick` y `reset`).
#[derive(Debug, Clone)]
pub struct MacroRunner {
    slots: [MacroSlot; InputButton::COUNT],
}

impl Default for MacroRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl MacroRunner {
    #[inline]
    pub const fn new() -> Self {
        Self {
            slots: [MacroSlot::new(); InputButton::COUNT],
        }
    }

    /// Devuelve `true` si algún slot tiene una macro Turbo, Toggle o Sequence activa.
    #[inline]
    pub fn has_active(&self) -> bool {
        let mut i = 0usize;
        while i < InputButton::COUNT {
            let s = &self.slots[i];
            if s.turbo_active || s.toggle_on || s.seq_running {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Avanza el estado de todas las macros usando `Instant::now()` (sin bloquear).
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        now: Instant,
        raw_buttons: u32,
        binds: &[CompiledBind; InputButton::COUNT],
        macros: &[CompiledMacro],
        out_buttons: &mut u32,
        out_l2: &mut u8,
        out_r2: &mut u8,
        kbm_events: &mut KbmEventQueue,
    ) {
        for &btn in &InputButton::ALL {
            let idx = btn.index();
            let pressed = (raw_buttons & (1u32 << idx)) != 0;
            let slot = &mut self.slots[idx];
            let rising = pressed && !slot.was_pressed;
            slot.was_pressed = pressed;

            let macro_idx = match binds[idx] {
                CompiledBind::Macro(mi) if mi < macros.len() => mi,
                _ => {
                    // Si el bind cambió o dejó de ser macro válida, liberar cualquier retención.
                    if slot.turbo_active || slot.toggle_on || slot.seq_running {
                        let prev_pressed = slot.was_pressed;
                        slot.reset_slot(kbm_events);
                        slot.was_pressed = prev_pressed;
                    }
                    continue;
                }
            };

            let def = &macros[macro_idx];
            match def.mode {
                MacroMode::Turbo { hz } => {
                    // Limpiar residuos si el slot cambió de modo.
                    if slot.toggle_on {
                        if let Some(t) = slot.toggle_target.take() {
                            emit_target_up(t, kbm_events);
                        }
                        slot.toggle_on = false;
                    }
                    if slot.seq_running {
                        slot.release_seq_kbm(kbm_events);
                        slot.seq_running = false;
                    }

                    let clamped_hz = hz.clamp(5, 30);
                    let half_period = Duration::from_secs_f32(1.0 / (2.0 * clamped_hz as f32));

                    if pressed {
                        let target = def.target;
                        if !slot.turbo_active || slot.turbo_target != target {
                            if slot.turbo_is_down {
                                if let Some(prev_t) = slot.turbo_target {
                                    emit_target_up(prev_t, kbm_events);
                                }
                            }
                            slot.turbo_active = true;
                            slot.turbo_target = target;
                            slot.turbo_is_down = true;
                            slot.turbo_next_at = Some(now + half_period);
                            if let Some(t) = target {
                                emit_target_down(t, kbm_events);
                            }
                        } else if let Some(next_at) = slot.turbo_next_at {
                            if now >= next_at {
                                slot.turbo_is_down = !slot.turbo_is_down;
                                slot.turbo_next_at = Some(now + half_period);
                                if let Some(t) = slot.turbo_target {
                                    if slot.turbo_is_down {
                                        emit_target_down(t, kbm_events);
                                    } else {
                                        emit_target_up(t, kbm_events);
                                    }
                                }
                            }
                        }

                        if slot.turbo_is_down {
                            if let Some(CompiledMacroTarget::Gamepad(gb)) = slot.turbo_target {
                                apply_gamepad_button(gb, out_buttons, out_l2, out_r2);
                            }
                        }
                    } else if slot.turbo_active {
                        if slot.turbo_is_down {
                            if let Some(t) = slot.turbo_target {
                                emit_target_up(t, kbm_events);
                            }
                        }
                        slot.turbo_active = false;
                        slot.turbo_is_down = false;
                        slot.turbo_next_at = None;
                        slot.turbo_target = None;
                    }
                }

                MacroMode::Toggle => {
                    // Limpiar residuos si el slot cambió de modo.
                    if slot.turbo_active {
                        if slot.turbo_is_down {
                            if let Some(t) = slot.turbo_target {
                                emit_target_up(t, kbm_events);
                            }
                        }
                        slot.turbo_active = false;
                        slot.turbo_is_down = false;
                        slot.turbo_next_at = None;
                        slot.turbo_target = None;
                    }
                    if slot.seq_running {
                        slot.release_seq_kbm(kbm_events);
                        slot.seq_running = false;
                    }

                    if rising {
                        if slot.toggle_on {
                            if let Some(t) = slot.toggle_target.take() {
                                emit_target_up(t, kbm_events);
                            }
                            slot.toggle_on = false;
                        } else if let Some(t) = def.target {
                            slot.toggle_on = true;
                            slot.toggle_target = Some(t);
                            emit_target_down(t, kbm_events);
                        }
                    }

                    if slot.toggle_on {
                        if let Some(CompiledMacroTarget::Gamepad(gb)) = slot.toggle_target {
                            apply_gamepad_button(gb, out_buttons, out_l2, out_r2);
                        }
                    }
                }

                MacroMode::Sequence => {
                    // Limpiar residuos si el slot cambió de modo.
                    if slot.turbo_active {
                        if slot.turbo_is_down {
                            if let Some(t) = slot.turbo_target {
                                emit_target_up(t, kbm_events);
                            }
                        }
                        slot.turbo_active = false;
                        slot.turbo_is_down = false;
                        slot.turbo_next_at = None;
                        slot.turbo_target = None;
                    }
                    if slot.toggle_on {
                        if let Some(t) = slot.toggle_target.take() {
                            emit_target_up(t, kbm_events);
                        }
                        slot.toggle_on = false;
                    }

                    if rising && !slot.seq_running && !def.steps.is_empty() {
                        slot.seq_running = true;
                        slot.seq_macro_index = macro_idx;
                        slot.seq_step_index = 0;
                        slot.seq_next_at = Some(now);
                        slot.seq_held_buttons = 0;
                        slot.seq_held_keys_len = 0;
                    }

                    if slot.seq_running {
                        if slot.seq_macro_index != macro_idx {
                            slot.release_seq_kbm(kbm_events);
                            slot.seq_running = false;
                        } else {
                            let steps = &def.steps;
                            while slot.seq_running {
                                let next_at = match slot.seq_next_at {
                                    Some(t) => t,
                                    None => break,
                                };
                                if now < next_at {
                                    break;
                                }
                                if slot.seq_step_index >= steps.len() {
                                    slot.release_seq_kbm(kbm_events);
                                    slot.seq_running = false;
                                    slot.seq_next_at = None;
                                    break;
                                }

                                let step = steps[slot.seq_step_index];
                                slot.seq_step_index += 1;

                                match step.action {
                                    MacroAction::PressButton(gb) => {
                                        slot.seq_held_buttons |= btn_bit(gb);
                                    }
                                    MacroAction::ReleaseButton(gb) => {
                                        slot.seq_held_buttons &= !btn_bit(gb);
                                    }
                                    MacroAction::PressKey {
                                        scan_code,
                                        extended,
                                    } => {
                                        slot.track_seq_key(scan_code, extended);
                                        let _ = kbm_events.push(KbmEvent::KeyDown {
                                            scan_code,
                                            extended,
                                        });
                                    }
                                    MacroAction::ReleaseKey {
                                        scan_code,
                                        extended,
                                    } => {
                                        slot.untrack_seq_key(scan_code, extended);
                                        let _ = kbm_events.push(KbmEvent::KeyUp {
                                            scan_code,
                                            extended,
                                        });
                                    }
                                    MacroAction::Delay => {}
                                }

                                if step.delay_ms > 0 {
                                    slot.seq_next_at =
                                        Some(now + Duration::from_millis(step.delay_ms as u64));
                                    break;
                                } else if slot.seq_step_index >= steps.len() {
                                    slot.release_seq_kbm(kbm_events);
                                    slot.seq_running = false;
                                    slot.seq_next_at = None;
                                    break;
                                }
                            }

                            if slot.seq_running {
                                apply_gamepad_mask(
                                    slot.seq_held_buttons,
                                    out_buttons,
                                    out_l2,
                                    out_r2,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// Libera de forma segura todas las teclas y botones de mouse retenidos por cualquier macro.
    pub fn reset(&mut self, kbm_events: &mut KbmEventQueue) {
        let mut i = 0usize;
        while i < InputButton::COUNT {
            self.slots[i].reset_slot(kbm_events);
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::schema::{MacroStep, MouseBtn};

    #[test]
    fn turbo_timing_toggles_at_half_period_and_releases_on_let_go() {
        let mut runner = MacroRunner::new();
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        binds[InputButton::PaddleRight.index()] = CompiledBind::Macro(0);

        let macros = [CompiledMacro {
            mode: MacroMode::Turbo { hz: 10 }, // half_period = 50 ms
            target: Some(CompiledMacroTarget::Key {
                scan_code: 0x39,
                extended: false,
            }),
            steps: Box::new([]),
        }];

        let t0 = Instant::now();
        let raw = btn_bit(InputButton::PaddleRight);
        let mut kbm = KbmEventQueue::new();
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);

        // t=0ms -> KeyDown
        runner.tick(t0, raw, &binds, &macros, &mut ob, &mut ol2, &mut or2, &mut kbm);
        assert_eq!(
            kbm.as_slice(),
            &[KbmEvent::KeyDown {
                scan_code: 0x39,
                extended: false,
            }]
        );
        assert!(runner.has_active());

        // t=30ms -> todavía no cambia
        kbm.clear();
        runner.tick(
            t0 + Duration::from_millis(30),
            raw,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert!(kbm.is_empty());

        // t=55ms -> KeyUp
        kbm.clear();
        runner.tick(
            t0 + Duration::from_millis(55),
            raw,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_eq!(
            kbm.as_slice(),
            &[KbmEvent::KeyUp {
                scan_code: 0x39,
                extended: false,
            }]
        );

        // t=110ms -> KeyDown
        kbm.clear();
        runner.tick(
            t0 + Duration::from_millis(110),
            raw,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_eq!(
            kbm.as_slice(),
            &[KbmEvent::KeyDown {
                scan_code: 0x39,
                extended: false,
            }]
        );

        // Soltar trigger -> KeyUp inmediato y has_active == false
        kbm.clear();
        runner.tick(
            t0 + Duration::from_millis(120),
            0,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_eq!(
            kbm.as_slice(),
            &[KbmEvent::KeyUp {
                scan_code: 0x39,
                extended: false,
            }]
        );
        assert!(!runner.has_active());
    }

    #[test]
    fn toggle_detects_rising_edge_only_and_supports_l2_coherence() {
        let mut runner = MacroRunner::new();
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        binds[InputButton::L3.index()] = CompiledBind::Macro(0);

        let macros = [CompiledMacro {
            mode: MacroMode::Toggle,
            target: Some(CompiledMacroTarget::Gamepad(InputButton::L2Click)),
            steps: Box::new([]),
        }];

        let t0 = Instant::now();
        let raw = btn_bit(InputButton::L3);
        let mut kbm = KbmEventQueue::new();

        // Primer flanco de subida -> activa L2Click + out_l2 = 255
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        runner.tick(t0, raw, &binds, &macros, &mut ob, &mut ol2, &mut or2, &mut kbm);
        assert_ne!(ob & btn_bit(InputButton::L2Click), 0);
        assert_eq!(ol2, 255);

        // Mantener pulsado -> sigue activo (no se apaga)
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        runner.tick(
            t0 + Duration::from_millis(16),
            raw,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_ne!(ob & btn_bit(InputButton::L2Click), 0);
        assert_eq!(ol2, 255);

        // Soltar -> sigue activo
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        runner.tick(
            t0 + Duration::from_millis(32),
            0,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_ne!(ob & btn_bit(InputButton::L2Click), 0);
        assert_eq!(ol2, 255);

        // Segundo flanco de subida -> apaga
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        runner.tick(
            t0 + Duration::from_millis(48),
            raw,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_eq!(ob & btn_bit(InputButton::L2Click), 0);
        assert_eq!(ol2, 0);
        assert!(!runner.has_active());
    }

    #[test]
    fn sequence_executes_timed_steps_and_cleans_up_on_finish() {
        let mut runner = MacroRunner::new();
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        binds[InputButton::PaddleLeft.index()] = CompiledBind::Macro(0);

        let macros = [CompiledMacro {
            mode: MacroMode::Sequence,
            target: None,
            steps: Box::new([
                MacroStep {
                    action: MacroAction::PressButton(InputButton::R2Click),
                    delay_ms: 0,
                },
                MacroStep {
                    action: MacroAction::PressKey {
                        scan_code: 0x1E,
                        extended: false,
                    },
                    delay_ms: 40,
                },
                // Dejar ReleaseKey fuera para comprobar limpieza automática al terminar.
                MacroStep {
                    action: MacroAction::ReleaseButton(InputButton::R2Click),
                    delay_ms: 0,
                },
            ]),
        }];

        let t0 = Instant::now();
        let mut kbm = KbmEventQueue::new();
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);

        // Inicia secuencia: avanza paso 0 (delay 0) y paso 1 (KeyDown, delay 40ms)
        runner.tick(
            t0,
            btn_bit(InputButton::PaddleLeft),
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_ne!(ob & btn_bit(InputButton::R2Click), 0);
        assert_eq!(or2, 255);
        assert_eq!(
            kbm.as_slice(),
            &[KbmEvent::KeyDown {
                scan_code: 0x1E,
                extended: false,
            }]
        );
        assert!(runner.has_active());

        // A los 20ms aún no avanza el paso 2
        kbm.clear();
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        runner.tick(
            t0 + Duration::from_millis(20),
            0,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_eq!(or2, 255);
        assert!(kbm.is_empty());

        // A los 45ms termina y libera automáticamente la tecla 0x1E
        kbm.clear();
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        runner.tick(
            t0 + Duration::from_millis(45),
            0,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert_eq!(ob & btn_bit(InputButton::R2Click), 0);
        assert_eq!(or2, 0);
        assert_eq!(
            kbm.as_slice(),
            &[KbmEvent::KeyUp {
                scan_code: 0x1E,
                extended: false,
            }]
        );
        assert!(!runner.has_active());
    }

    #[test]
    fn reset_releases_all_held_turbo_toggle_and_sequence_inputs() {
        let mut runner = MacroRunner::new();
        let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
        binds[InputButton::Cross.index()] = CompiledBind::Macro(0); // Turbo MouseLeft
        binds[InputButton::Circle.index()] = CompiledBind::Macro(1); // Toggle Key 0x1F
        binds[InputButton::Square.index()] = CompiledBind::Macro(2); // Sequence Key 0x20

        let macros = [
            CompiledMacro {
                mode: MacroMode::Turbo { hz: 10 },
                target: Some(CompiledMacroTarget::Mouse(MouseBtn::Left)),
                steps: Box::new([]),
            },
            CompiledMacro {
                mode: MacroMode::Toggle,
                target: Some(CompiledMacroTarget::Key {
                    scan_code: 0x1F,
                    extended: false,
                }),
                steps: Box::new([]),
            },
            CompiledMacro {
                mode: MacroMode::Sequence,
                target: None,
                steps: Box::new([
                    MacroStep {
                        action: MacroAction::PressKey {
                            scan_code: 0x20,
                            extended: true,
                        },
                        delay_ms: 500,
                    },
                    MacroStep {
                        action: MacroAction::Delay,
                        delay_ms: 100,
                    },
                ]),
            },
        ];

        let mut kbm = KbmEventQueue::new();
        let (mut ob, mut ol2, mut or2) = (0, 0, 0);
        let raw = btn_bit(InputButton::Cross)
            | btn_bit(InputButton::Circle)
            | btn_bit(InputButton::Square);
        runner.tick(
            Instant::now(),
            raw,
            &binds,
            &macros,
            &mut ob,
            &mut ol2,
            &mut or2,
            &mut kbm,
        );
        assert!(runner.has_active());

        // Reset debe soltar MouseLeft, Key 0x1F y Key 0x20 (extended)
        kbm.clear();
        runner.reset(&mut kbm);
        assert!(!runner.has_active());
        assert_eq!(kbm.len(), 3);
        assert!(kbm.as_slice().contains(&KbmEvent::MouseUp(MouseBtn::Left)));
        assert!(kbm.as_slice().contains(&KbmEvent::KeyUp {
            scan_code: 0x1F,
            extended: false,
        }));
        assert!(kbm.as_slice().contains(&KbmEvent::KeyUp {
            scan_code: 0x20,
            extended: true,
        }));
    }
}

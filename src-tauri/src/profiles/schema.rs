//! Structs de perfiles (SecciÃ³n 8), `CompiledProfile`, `RuntimeConfig` y `AppSettings`.
//!
//! `Profile` es cÃ³modo para JSON/IPC (`HashMap`, `String`, `Vec`).
//! `CompiledProfile` es `Copy`, sin heap: lo consume el hilo Engine vÃ­a `ArcSwap`.
//! `RuntimeConfig` agrupa `CompiledProfile` + tabla compilada de macros (`Box<[CompiledMacro]>`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OutputMode {
    #[default]
    Xbox360,
    DualShock4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DeadzoneMode {
    #[default]
    Radial,
    Elliptical,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StickConfig {
    pub center_x: f32,
    pub center_y: f32,
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub deadzone_mode: DeadzoneMode,
    pub deadzone_x: f32,
    pub deadzone_y: f32,
    pub outer_deadzone: f32,
    pub response_gamma: f32,
    pub anti_deadzone: f32,
    pub jitter_filter_enabled: bool,
    pub jitter_alpha: f32,
    pub jitter_threshold: f32,
}

impl Default for StickConfig {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            min_x: -1.0,
            max_x: 1.0,
            min_y: -1.0,
            max_y: 1.0,
            deadzone_mode: DeadzoneMode::Radial,
            deadzone_x: 0.05,
            deadzone_y: 0.05,
            outer_deadzone: 1.0,
            response_gamma: 1.0,
            anti_deadzone: 0.0,
            jitter_filter_enabled: false,
            jitter_alpha: 0.25,
            jitter_threshold: 0.02,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TriggerConfig {
    pub min_threshold: f32,
    pub max_threshold: f32,
    pub hair_trigger_digital: bool,
}

impl Default for TriggerConfig {
    fn default() -> Self {
        Self {
            min_threshold: 0.05,
            max_threshold: 1.0,
            hair_trigger_digital: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputButton {
    Cross,
    Circle,
    Square,
    Triangle,
    L1,
    R1,
    L2Click,
    R2Click,
    L3,
    R3,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Create,
    Options,
    Ps,
    TouchpadClick,
    Mute,
    // DualSense Edge (0x0DF2)
    FnLeft,
    FnRight,
    PaddleLeft,
    PaddleRight,
}

impl InputButton {
    /// NÃºmero total de botones (tamaÃ±o de la tabla fija de binds).
    pub const COUNT: usize = 23;

    pub const ALL: [InputButton; Self::COUNT] = [
        InputButton::Cross,
        InputButton::Circle,
        InputButton::Square,
        InputButton::Triangle,
        InputButton::L1,
        InputButton::R1,
        InputButton::L2Click,
        InputButton::R2Click,
        InputButton::L3,
        InputButton::R3,
        InputButton::DpadUp,
        InputButton::DpadDown,
        InputButton::DpadLeft,
        InputButton::DpadRight,
        InputButton::Create,
        InputButton::Options,
        InputButton::Ps,
        InputButton::TouchpadClick,
        InputButton::Mute,
        InputButton::FnLeft,
        InputButton::FnRight,
        InputButton::PaddleLeft,
        InputButton::PaddleRight,
    ];

    /// Ãndice estable `0..COUNT` para la tabla `[CompiledBind; COUNT]`.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseBtn {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindTarget {
    GamepadButton(InputButton),
    Key { scan_code: u16, extended: bool },
    MouseButton { button: MouseBtn },
    Macro { macro_id: String },
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroMode {
    /// Ejecuta pasos una vez al presionar.
    Sequence,
    /// Rapid-fire (5..=30 Hz) mientras se mantiene.
    Turbo { hz: u8 },
    /// Un toque mantiene activo, otro toque suelta.
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroAction {
    PressButton(InputButton),
    ReleaseButton(InputButton),
    PressKey { scan_code: u16, extended: bool },
    ReleaseKey { scan_code: u16, extended: bool },
    Delay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroStep {
    pub action: MacroAction,
    pub delay_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroDef {
    pub id: String,
    pub name: String,
    pub mode: MacroMode,
    /// Usado por Turbo / Toggle.
    pub target: Option<BindTarget>,
    /// Usado por Sequence.
    pub steps: Vec<MacroStep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub enabled: bool,
    pub output_mode: OutputMode,
    pub left_stick: StickConfig,
    pub right_stick: StickConfig,
    pub l2: TriggerConfig,
    pub r2: TriggerConfig,
    pub remaps: HashMap<InputButton, BindTarget>,
    pub macros: Vec<MacroDef>,
    /// ej. ["r5apex.exe", "cs2.exe"] (case-insensitive)
    pub linked_exes: Vec<String>,
    pub led_rgb: [u8; 3],
    pub led_battery_indicator: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "Default".to_string(),
            is_default: true,
            enabled: true,
            output_mode: OutputMode::DualShock4,
            left_stick: StickConfig::default(),
            right_stick: StickConfig::default(),
            l2: TriggerConfig::default(),
            r2: TriggerConfig::default(),
            remaps: HashMap::new(),
            macros: Vec::new(),
            linked_exes: Vec::new(),
            led_rgb: [0, 120, 255],
            led_battery_indicator: false,
        }
    }
}

// ---------------------------------------------------------------------------
// CompiledProfile (hot loop, Copy, sin heap)
// ---------------------------------------------------------------------------

/// Destino de un botÃ³n ya resuelto. `Copy`, sin `String`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompiledBind {
    /// Sin remapeo: el botÃ³n pasa tal cual.
    #[default]
    Passthrough,
    Gamepad(InputButton),
    Key { scan_code: u16, extended: bool },
    Mouse(MouseBtn),
    /// Ãndice dentro de la tabla de macros compiladas (Fase 4).
    Macro(usize),
    Disabled,
}

/// VersiÃ³n `Copy` del perfil activo para el Engine (publicada vÃ­a `ArcSwap`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledProfile {
    pub enabled: bool,
    pub output_mode: OutputMode,
    pub left_stick: StickConfig,
    pub right_stick: StickConfig,
    pub l2: TriggerConfig,
    pub r2: TriggerConfig,
    pub binds: [CompiledBind; InputButton::COUNT],
    pub led_rgb: [u8; 3],
    pub led_battery_indicator: bool,
}

impl Default for CompiledProfile {
    fn default() -> Self {
        Self {
            enabled: true,
            output_mode: OutputMode::Xbox360,
            left_stick: StickConfig::default(),
            right_stick: StickConfig::default(),
            l2: TriggerConfig::default(),
            r2: TriggerConfig::default(),
            binds: [CompiledBind::Passthrough; InputButton::COUNT],
            led_rgb: [0, 120, 255],
            led_battery_indicator: false,
        }
    }
}

/// Destino compilado para macros `Turbo` y `Toggle` (`Copy`, sin macros recursivos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompiledMacroTarget {
    Gamepad(InputButton),
    Key { scan_code: u16, extended: bool },
    Mouse(MouseBtn),
}

/// Macro compilada fuera del hot loop: sin `String`, sin `HashMap`, acceso O(1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledMacro {
    pub mode: MacroMode,
    pub target: Option<CompiledMacroTarget>,
    pub steps: Box<[MacroStep]>,
}

/// ConfiguraciÃ³n completa publicada lock-free al hilo Engine vÃ­a `ArcSwap`.
#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub profile_id: String,
    pub revision: u64,
    pub profile: CompiledProfile,
    pub macros: Box<[CompiledMacro]>,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            profile_id: "default".to_string(),
            revision: 0,
            profile: CompiledProfile::default(),
            macros: Box::new([]),
        }
    }
}

/// Compila `Profile -> CompiledProfile` fuera del hot loop.
///
/// Resuelve remapeos a una tabla fija `[CompiledBind; InputButton::COUNT]` y los
/// `macro_id` a su Ã­ndice `usize` dentro de `p.macros`. Si un `macro_id` no existe,
/// cae limpiamente a `CompiledBind::Passthrough`.
pub fn compile_profile(p: &Profile) -> CompiledProfile {
    let mut binds = [CompiledBind::Passthrough; InputButton::COUNT];
    for (&src, target) in &p.remaps {
        binds[src.index()] = match target {
            BindTarget::GamepadButton(dst) => CompiledBind::Gamepad(*dst),
            BindTarget::Key {
                scan_code,
                extended,
            } => CompiledBind::Key {
                scan_code: *scan_code,
                extended: *extended,
            },
            BindTarget::MouseButton { button } => CompiledBind::Mouse(*button),
            BindTarget::Macro { macro_id } => p
                .macros
                .iter()
                .position(|m| &m.id == macro_id)
                .map(CompiledBind::Macro)
                .unwrap_or(CompiledBind::Passthrough),
            BindTarget::Disabled => CompiledBind::Disabled,
        };
    }

    CompiledProfile {
        enabled: p.enabled,
        output_mode: p.output_mode,
        left_stick: p.left_stick,
        right_stick: p.right_stick,
        l2: p.l2,
        r2: p.r2,
        binds,
        led_rgb: p.led_rgb,
        led_battery_indicator: p.led_battery_indicator,
    }
}

/// Compila `Profile -> RuntimeConfig` incluyendo tabla de macros lista para el hot loop.
pub fn compile_runtime_config(p: &Profile, revision: u64) -> RuntimeConfig {
    let profile = compile_profile(p);
    let macros: Box<[CompiledMacro]> = p
        .macros
        .iter()
        .map(|m| {
            let mode = match m.mode {
                MacroMode::Turbo { hz } => MacroMode::Turbo { hz: hz.clamp(5, 30) },
                other => other,
            };
            let target = m.target.as_ref().and_then(|t| match t {
                BindTarget::GamepadButton(btn) => Some(CompiledMacroTarget::Gamepad(*btn)),
                BindTarget::Key {
                    scan_code,
                    extended,
                } => Some(CompiledMacroTarget::Key {
                    scan_code: *scan_code,
                    extended: *extended,
                }),
                BindTarget::MouseButton { button } => Some(CompiledMacroTarget::Mouse(*button)),
                // Evitar macros recursivos o destinos nulos dentro de Turbo/Toggle.
                BindTarget::Macro { .. } | BindTarget::Disabled => None,
            });
            CompiledMacro {
                mode,
                target,
                steps: m.steps.clone().into_boxed_slice(),
            }
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();

    RuntimeConfig {
        profile_id: p.id.clone(),
        revision,
        profile,
        macros,
    }
}

// ---------------------------------------------------------------------------
// ConfiguraciÃ³n global (`settings.json`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    Simple,
    #[default]
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrayNotificationMode {
    Always,
    #[default]
    FirstTimeOnly,
    Never,
}

fn default_true() -> bool {
    true
}

fn default_language() -> String {
    "es".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub auto_switch_enabled: bool,
    pub theme: ThemeMode,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_true")]
    pub minimize_to_tray_on_close: bool,
    pub tray_notification_mode: TrayNotificationMode,
    pub tray_notification_shown: bool,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub auto_hide_dualsense: bool,
    pub onboarding_completed: bool,
    pub ui_mode: UiMode,
    pub active_profile_id: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_switch_enabled: true,
            theme: ThemeMode::Dark,
            language: default_language(),
            minimize_to_tray_on_close: true,
            tray_notification_mode: TrayNotificationMode::FirstTimeOnly,
            tray_notification_shown: false,
            start_with_windows: false,
            start_minimized: false,
            auto_hide_dualsense: true,
            onboarding_completed: false,
            ui_mode: UiMode::Advanced,
            active_profile_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_indices_match_all_table() {
        for (i, b) in InputButton::ALL.iter().enumerate() {
            assert_eq!(b.index(), i);
        }
        assert_eq!(InputButton::PaddleRight.index(), InputButton::COUNT - 1);
    }

    #[test]
    fn profile_json_roundtrip() {
        let mut p = Profile::default();
        p.remaps.insert(InputButton::Cross, BindTarget::Disabled);
        p.remaps.insert(
            InputButton::PaddleLeft,
            BindTarget::Key { scan_code: 0x1E, extended: false },
        );
        let json = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&json).unwrap();
        assert_eq!(p, back);
    }

    #[test]
    fn compiled_profile_is_copy() {
        fn assert_copy<T: Copy>() {}
        assert_copy::<CompiledProfile>();
        assert_copy::<CompiledBind>();
        assert_copy::<CompiledMacroTarget>();
        assert_copy::<MacroAction>();
        assert_copy::<MacroStep>();
    }

    #[test]
    fn compile_runtime_config_resolves_all_bind_kinds_and_clamps_turbo() {
        let mut p = Profile::default();
        p.id = "custom".to_string();
        p.macros.push(MacroDef {
            id: "turbo-fire".to_string(),
            name: "Turbo Fire".to_string(),
            mode: MacroMode::Turbo { hz: 99 }, // debe clampearse a 30
            target: Some(BindTarget::GamepadButton(InputButton::R2Click)),
            steps: Vec::new(),
        });
        p.macros.push(MacroDef {
            id: "recursive-ignored".to_string(),
            name: "Recursive".to_string(),
            mode: MacroMode::Toggle,
            target: Some(BindTarget::Macro {
                macro_id: "turbo-fire".to_string(),
            }),
            steps: Vec::new(),
        });
        p.macros.push(MacroDef {
            id: "low-turbo".to_string(),
            name: "Slow Turbo".to_string(),
            mode: MacroMode::Turbo { hz: 1 }, // debe clampearse a 5
            target: Some(BindTarget::Key {
                scan_code: 0x39,
                extended: false,
            }),
            steps: Vec::new(),
        });

        p.remaps
            .insert(InputButton::Cross, BindTarget::GamepadButton(InputButton::Circle));
        p.remaps.insert(
            InputButton::Square,
            BindTarget::Key {
                scan_code: 0x1E,
                extended: false,
            },
        );
        p.remaps.insert(
            InputButton::Triangle,
            BindTarget::MouseButton {
                button: MouseBtn::Left,
            },
        );
        p.remaps.insert(InputButton::Mute, BindTarget::Disabled);
        p.remaps.insert(
            InputButton::PaddleRight,
            BindTarget::Macro {
                macro_id: "turbo-fire".to_string(),
            },
        );
        p.remaps.insert(
            InputButton::PaddleLeft,
            BindTarget::Macro {
                macro_id: "missing-macro".to_string(),
            },
        );

        let rt = compile_runtime_config(&p, 7);
        assert_eq!(rt.profile_id, "custom");
        assert_eq!(rt.revision, 7);
        assert_eq!(
            rt.profile.binds[InputButton::Cross.index()],
            CompiledBind::Gamepad(InputButton::Circle)
        );
        assert_eq!(
            rt.profile.binds[InputButton::Square.index()],
            CompiledBind::Key {
                scan_code: 0x1E,
                extended: false,
            }
        );
        assert_eq!(
            rt.profile.binds[InputButton::Triangle.index()],
            CompiledBind::Mouse(MouseBtn::Left)
        );
        assert_eq!(
            rt.profile.binds[InputButton::Mute.index()],
            CompiledBind::Disabled
        );
        assert_eq!(
            rt.profile.binds[InputButton::PaddleRight.index()],
            CompiledBind::Macro(0)
        );
        assert_eq!(
            rt.profile.binds[InputButton::PaddleLeft.index()],
            CompiledBind::Passthrough
        );
        assert_eq!(
            rt.profile.binds[InputButton::Options.index()],
            CompiledBind::Passthrough
        );

        assert_eq!(rt.macros.len(), 3);
        assert_eq!(rt.macros[0].mode, MacroMode::Turbo { hz: 30 });
        assert_eq!(
            rt.macros[0].target,
            Some(CompiledMacroTarget::Gamepad(InputButton::R2Click))
        );
        assert_eq!(rt.macros[1].target, None);
        assert_eq!(rt.macros[2].mode, MacroMode::Turbo { hz: 5 });
        assert_eq!(
            rt.macros[2].target,
            Some(CompiledMacroTarget::Key {
                scan_code: 0x39,
                extended: false,
            })
        );
    }

    #[test]
    fn app_settings_defaults_and_json_roundtrip() {
        let from_empty: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, AppSettings::default());
        assert!(from_empty.auto_switch_enabled);
        assert_eq!(from_empty.theme, ThemeMode::Dark);
        assert_eq!(from_empty.language, "es");
        assert!(from_empty.minimize_to_tray_on_close);
        assert_eq!(from_empty.tray_notification_mode, TrayNotificationMode::FirstTimeOnly);
        assert!(!from_empty.onboarding_completed);
        assert_eq!(from_empty.ui_mode, UiMode::Advanced);

        let custom = AppSettings {
            auto_switch_enabled: false,
            theme: ThemeMode::Light,
            language: "en".to_string(),
            minimize_to_tray_on_close: false,
            tray_notification_mode: TrayNotificationMode::Never,
            tray_notification_shown: true,
            start_with_windows: true,
            start_minimized: true,
            auto_hide_dualsense: true,
            onboarding_completed: true,
            ui_mode: UiMode::Simple,
            active_profile_id: Some("fps-precision".to_string()),
        };
        let json = serde_json::to_string(&custom).unwrap();
        let back: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(custom, back);
    }
}

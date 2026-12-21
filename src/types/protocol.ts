// Tipos TypeScript espejo exacto de los structs Serde en Rust (Sticky).

export type OutputMode = "Xbox360" | "DualShock4";
export type DeadzoneMode = "Radial" | "Elliptical";
export type StickSide = "left" | "right";
export type ThemeMode = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";
export type UiMode = "simple" | "advanced";
export type TrayNotificationMode = "always" | "first_time_only" | "never";

export interface StickConfig {
  center_x: number;
  center_y: number;
  min_x: number;
  max_x: number;
  min_y: number;
  max_y: number;
  deadzone_mode: DeadzoneMode;
  deadzone_x: number;
  deadzone_y: number;
  outer_deadzone: number;
  response_gamma: number;
  anti_deadzone: number;
  jitter_filter_enabled: boolean;
  jitter_alpha: number;
  jitter_threshold: number;
}

export interface TriggerConfig {
  min_threshold: number;
  max_threshold: number;
  hair_trigger_digital: boolean;
}

// Orden exacto que `InputButton::ALL` en `src-tauri/src/profiles/schema.rs` (0..22).
export const INPUT_BUTTONS = [
  "Cross",
  "Circle",
  "Square",
  "Triangle",
  "L1",
  "R1",
  "L2Click",
  "R2Click",
  "L3",
  "R3",
  "DpadUp",
  "DpadDown",
  "DpadLeft",
  "DpadRight",
  "Create",
  "Options",
  "Ps",
  "TouchpadClick",
  "Mute",
  "FnLeft",
  "FnRight",
  "PaddleLeft",
  "PaddleRight",
] as const;

export type InputButton = (typeof INPUT_BUTTONS)[number];

export const EDGE_BUTTONS: readonly InputButton[] = [
  "FnLeft",
  "FnRight",
  "PaddleLeft",
  "PaddleRight",
];

export type ButtonCategory = "face" | "shoulder" | "dpad" | "system" | "edge";

export interface ButtonMeta {
  ps: string;
  xbox: string;
  short: string;
  category: ButtonCategory;
}

export const BUTTON_META: Record<InputButton, ButtonMeta> = {
  Cross: { ps: "Cruz (Ã—)", xbox: "A", short: "Ã—", category: "face" },
  Circle: { ps: "CÃ­rculo (â—‹)", xbox: "B", short: "â—‹", category: "face" },
  Square: { ps: "Cuadrado (â–¡)", xbox: "X", short: "â–¡", category: "face" },
  Triangle: { ps: "TriÃ¡ngulo (â–³)", xbox: "Y", short: "â–³", category: "face" },
  L1: { ps: "L1", xbox: "LB", short: "L1", category: "shoulder" },
  R1: { ps: "R1", xbox: "RB", short: "R1", category: "shoulder" },
  L2Click: { ps: "L2 (Click)", xbox: "LT", short: "L2", category: "shoulder" },
  R2Click: { ps: "R2 (Click)", xbox: "RT", short: "R2", category: "shoulder" },
  L3: { ps: "L3", xbox: "LS", short: "L3", category: "shoulder" },
  R3: { ps: "R3", xbox: "RS", short: "R3", category: "shoulder" },
  DpadUp: { ps: "D-Pad Arriba", xbox: "Up", short: "â†‘", category: "dpad" },
  DpadDown: { ps: "D-Pad Abajo", xbox: "Down", short: "â†“", category: "dpad" },
  DpadLeft: { ps: "D-Pad Izquierda", xbox: "Left", short: "â†", category: "dpad" },
  DpadRight: { ps: "D-Pad Derecha", xbox: "Right", short: "â†’", category: "dpad" },
  Create: { ps: "Create / Share", xbox: "View", short: "CR", category: "system" },
  Options: { ps: "Options", xbox: "Menu", short: "OP", category: "system" },
  Ps: { ps: "BotÃ³n PS", xbox: "Guide", short: "PS", category: "system" },
  TouchpadClick: { ps: "Touchpad Click", xbox: "â€”", short: "TP", category: "system" },
  Mute: { ps: "Mute Mic", xbox: "â€”", short: "MU", category: "system" },
  FnLeft: { ps: "Fn Izq (Edge)", xbox: "â€”", short: "FL", category: "edge" },
  FnRight: { ps: "Fn Der (Edge)", xbox: "â€”", short: "FR", category: "edge" },
  PaddleLeft: { ps: "Paddle Izq (Edge)", xbox: "â€”", short: "PL", category: "edge" },
  PaddleRight: { ps: "Paddle Der (Edge)", xbox: "â€”", short: "PR", category: "edge" },
};

const BUTTON_INDEX_MAP: Record<InputButton, number> = INPUT_BUTTONS.reduce(
  (acc, btn, idx) => {
    acc[btn] = idx;
    return acc;
  },
  {} as Record<InputButton, number>,
);

export function buttonIndex(btn: InputButton): number {
  return BUTTON_INDEX_MAP[btn];
}

export function isButtonPressed(mask: number, btn: InputButton): boolean {
  return (mask & (1 << BUTTON_INDEX_MAP[btn])) !== 0;
}

export type MouseBtn = "Left" | "Right" | "Middle" | "X1" | "X2";
export const MOUSE_BUTTONS: readonly MouseBtn[] = ["Left", "Right", "Middle", "X1", "X2"];

export type BindTarget =
  | { GamepadButton: InputButton }
  | { Key: { scan_code: number; extended: boolean } }
  | { MouseButton: { button: MouseBtn } }
  | { Macro: { macro_id: string } }
  | "Disabled";

export type MacroMode = "Sequence" | { Turbo: { hz: number } } | "Toggle";

export type MacroAction =
  | { PressButton: InputButton }
  | { ReleaseButton: InputButton }
  | { PressKey: { scan_code: number; extended: boolean } }
  | { ReleaseKey: { scan_code: number; extended: boolean } }
  | "Delay";

export interface MacroStep {
  action: MacroAction;
  delay_ms: number;
}

export interface MacroDef {
  id: string;
  name: string;
  mode: MacroMode;
  target: BindTarget | null;
  steps: MacroStep[];
}

export interface Profile {
  id: string;
  name: string;
  is_default: boolean;
  enabled: boolean;
  output_mode: OutputMode;
  left_stick: StickConfig;
  right_stick: StickConfig;
  l2: TriggerConfig;
  r2: TriggerConfig;
  remaps: Partial<Record<InputButton, BindTarget>>;
  macros: MacroDef[];
  linked_exes: string[];
  led_rgb: [number, number, number];
  led_battery_indicator: boolean;
}

export interface TelemetryFrame {
  connected: boolean;
  demo_mode: boolean;
  is_edge: boolean;
  transport: "usb" | "bluetooth" | "demo" | null;
  battery_percent: number;
  charge_status: "discharging" | "charging" | "full" | "error";
  polling_hz: number;
  correction_enabled: boolean;
  output_mode: OutputMode;
  virtual_pad_active: boolean;
  raw_lx: number;
  raw_ly: number;
  raw_rx: number;
  raw_ry: number;
  raw_lx_u8: number;
  raw_ly_u8: number;
  raw_rx_u8: number;
  raw_ry_u8: number;
  raw_l2: number;
  raw_r2: number;
  lx: number;
  ly: number;
  rx: number;
  ry: number;
  l2: number;
  r2: number;
  raw_buttons: number;
  buttons: number;
  rumble_left: number;
  rumble_right: number;
  active_error: string | null;
}

export const DEFAULT_TELEMETRY_FRAME: TelemetryFrame = {
  connected: false,
  demo_mode: false,
  is_edge: false,
  transport: null,
  battery_percent: 0,
  charge_status: "discharging",
  polling_hz: 0,
  correction_enabled: true,
  output_mode: "DualShock4",
  virtual_pad_active: false,
  raw_lx: 0,
  raw_ly: 0,
  raw_rx: 0,
  raw_ry: 0,
  raw_lx_u8: 128,
  raw_ly_u8: 128,
  raw_rx_u8: 128,
  raw_ry_u8: 128,
  raw_l2: 0,
  raw_r2: 0,
  lx: 0,
  ly: 0,
  rx: 0,
  ry: 0,
  l2: 0,
  r2: 0,
  raw_buttons: 0,
  buttons: 0,
  rumble_left: 0,
  rumble_right: 0,
  active_error: null,
};

export interface DriverStatus {
  vigembus_installed: boolean;
  vigembus_running: boolean;
  vigembus_url: string;
  hidhide_installed: boolean;
  hidhide_running: boolean;
  hidhide_cli_path: string | null;
  hidhide_url: string;
}

export interface HidHideStatus {
  available: boolean;
  cloaking_active: boolean;
  hidden_paths: string[];
  whitelisted_exe: string | null;
  dirty_session_recovered: boolean;
  dirty_session_pending: boolean;
  warning: string | null;
  last_error: string | null;
}

export interface DriverFullStatus {
  drivers: DriverStatus;
  hidhide: HidHideStatus;
}

export type DriverTarget = "vigembus" | "hidhide" | "all";

export interface DriverInstallProgress {
  target: string;
  stage: string;
  message: string;
}

export interface DriverInstallResult {
  installed_vigembus: boolean;
  installed_hidhide: boolean;
  reboot_recommended: boolean;
  message: string;
}

export interface DriverInstallResponse {
  result: DriverInstallResult;
  status: DriverFullStatus;
}

export interface AppSettings {
  auto_switch_enabled: boolean;
  theme: ThemeMode;
  language: "es" | "en";
  minimize_to_tray_on_close: boolean;
  tray_notification_mode: TrayNotificationMode;
  tray_notification_shown: boolean;
  start_with_windows: boolean;
  start_minimized: boolean;
  auto_hide_dualsense: boolean;
  onboarding_completed: boolean;
  ui_mode: UiMode;
  active_profile_id: string | null;
}

export const DEFAULT_APP_SETTINGS: AppSettings = {
  auto_switch_enabled: true,
  theme: "dark",
  language: "es",
  minimize_to_tray_on_close: true,
  tray_notification_mode: "first_time_only",
  tray_notification_shown: false,
  start_with_windows: false,
  start_minimized: false,
  auto_hide_dualsense: true,
  onboarding_completed: false,
  ui_mode: "advanced",
  active_profile_id: null,
};

export const DEFAULT_STICK_CONFIG: StickConfig = {
  center_x: 0,
  center_y: 0,
  min_x: -1,
  max_x: 1,
  min_y: -1,
  max_y: 1,
  deadzone_mode: "Radial",
  deadzone_x: 0.05,
  deadzone_y: 0.05,
  outer_deadzone: 1.0,
  response_gamma: 1.0,
  anti_deadzone: 0.0,
  jitter_filter_enabled: false,
  jitter_alpha: 0.25,
  jitter_threshold: 0.02,
};

export const DEFAULT_TRIGGER_CONFIG: TriggerConfig = {
  min_threshold: 0.05,
  max_threshold: 1.0,
  hair_trigger_digital: false,
};

export function createDefaultProfile(id = "default", name = "Default"): Profile {
  return {
    id,
    name,
    is_default: id === "default",
    enabled: true,
    output_mode: "DualShock4",
    left_stick: { ...DEFAULT_STICK_CONFIG },
    right_stick: { ...DEFAULT_STICK_CONFIG },
    l2: { ...DEFAULT_TRIGGER_CONFIG },
    r2: { ...DEFAULT_TRIGGER_CONFIG },
    remaps: {},
    macros: [],
    linked_exes: [],
    led_rgb: [0, 120, 255],
    led_battery_indicator: false,
  };
}

// ---------------------------------------------------------------------------
// CalibraciÃ³n y diagnÃ³stico (SecciÃ³n 7)
// ---------------------------------------------------------------------------

export interface RestResult {
  cx: number;
  cy: number;
  std_x: number;
  std_y: number;
  noise_x: number;
  noise_y: number;
}

export interface HysteresisResult {
  hyst_x: number;
  hyst_y: number;
}

export interface CircularityResult {
  min_x: number;
  max_x: number;
  min_y: number;
  max_y: number;
  circularity_error_pct: number;
  sectors_visited: number;
  r_max: number[];
}

export type StickHealth = "Healthy" | "Mild" | "Moderate" | "Severe";

export interface StickDiagnosis {
  recommended_dz_x: number;
  recommended_dz_y: number;
  suggested_mode: DeadzoneMode;
  worst: number;
  health: StickHealth;
}

export interface CalibrationReport {
  rest: RestResult;
  hysteresis: HysteresisResult;
  circularity: CircularityResult;
  diagnosis: StickDiagnosis;
}

// ---------------------------------------------------------------------------
// Tabla fÃ­sica de Scan Codes (IBM PC Set 1, compatible con output/sendinput.rs)
// ---------------------------------------------------------------------------

export interface ScanCodeEntry {
  code: string;
  label: string;
  scan_code: number;
  extended: boolean;
}

export const SCAN_CODE_ENTRIES: readonly ScanCodeEntry[] = [
  // Letras
  { code: "KeyA", label: "A", scan_code: 0x1e, extended: false },
  { code: "KeyB", label: "B", scan_code: 0x30, extended: false },
  { code: "KeyC", label: "C", scan_code: 0x2e, extended: false },
  { code: "KeyD", label: "D", scan_code: 0x20, extended: false },
  { code: "KeyE", label: "E", scan_code: 0x12, extended: false },
  { code: "KeyF", label: "F", scan_code: 0x21, extended: false },
  { code: "KeyG", label: "G", scan_code: 0x22, extended: false },
  { code: "KeyH", label: "H", scan_code: 0x23, extended: false },
  { code: "KeyI", label: "I", scan_code: 0x17, extended: false },
  { code: "KeyJ", label: "J", scan_code: 0x24, extended: false },
  { code: "KeyK", label: "K", scan_code: 0x25, extended: false },
  { code: "KeyL", label: "L", scan_code: 0x26, extended: false },
  { code: "KeyM", label: "M", scan_code: 0x32, extended: false },
  { code: "KeyN", label: "N", scan_code: 0x31, extended: false },
  { code: "KeyO", label: "O", scan_code: 0x18, extended: false },
  { code: "KeyP", label: "P", scan_code: 0x19, extended: false },
  { code: "KeyQ", label: "Q", scan_code: 0x10, extended: false },
  { code: "KeyR", label: "R", scan_code: 0x13, extended: false },
  { code: "KeyS", label: "S", scan_code: 0x1f, extended: false },
  { code: "KeyT", label: "T", scan_code: 0x14, extended: false },
  { code: "KeyU", label: "U", scan_code: 0x16, extended: false },
  { code: "KeyV", label: "V", scan_code: 0x2f, extended: false },
  { code: "KeyW", label: "W", scan_code: 0x11, extended: false },
  { code: "KeyX", label: "X", scan_code: 0x2d, extended: false },
  { code: "KeyY", label: "Y", scan_code: 0x15, extended: false },
  { code: "KeyZ", label: "Z", scan_code: 0x2c, extended: false },
  // Fila numÃ©rica
  { code: "Digit1", label: "1", scan_code: 0x02, extended: false },
  { code: "Digit2", label: "2", scan_code: 0x03, extended: false },
  { code: "Digit3", label: "3", scan_code: 0x04, extended: false },
  { code: "Digit4", label: "4", scan_code: 0x05, extended: false },
  { code: "Digit5", label: "5", scan_code: 0x06, extended: false },
  { code: "Digit6", label: "6", scan_code: 0x07, extended: false },
  { code: "Digit7", label: "7", scan_code: 0x08, extended: false },
  { code: "Digit8", label: "8", scan_code: 0x09, extended: false },
  { code: "Digit9", label: "9", scan_code: 0x0a, extended: false },
  { code: "Digit0", label: "0", scan_code: 0x0b, extended: false },
  // FunciÃ³n
  { code: "F1", label: "F1", scan_code: 0x3b, extended: false },
  { code: "F2", label: "F2", scan_code: 0x3c, extended: false },
  { code: "F3", label: "F3", scan_code: 0x3d, extended: false },
  { code: "F4", label: "F4", scan_code: 0x3e, extended: false },
  { code: "F5", label: "F5", scan_code: 0x3f, extended: false },
  { code: "F6", label: "F6", scan_code: 0x40, extended: false },
  { code: "F7", label: "F7", scan_code: 0x41, extended: false },
  { code: "F8", label: "F8", scan_code: 0x42, extended: false },
  { code: "F9", label: "F9", scan_code: 0x43, extended: false },
  { code: "F10", label: "F10", scan_code: 0x44, extended: false },
  { code: "F11", label: "F11", scan_code: 0x57, extended: false },
  { code: "F12", label: "F12", scan_code: 0x58, extended: false },
  // Control / modificadores
  { code: "Escape", label: "Escape", scan_code: 0x01, extended: false },
  { code: "Tab", label: "Tab", scan_code: 0x0f, extended: false },
  { code: "CapsLock", label: "CapsLock", scan_code: 0x3a, extended: false },
  { code: "ShiftLeft", label: "LShift", scan_code: 0x2a, extended: false },
  { code: "ShiftRight", label: "RShift", scan_code: 0x36, extended: false },
  { code: "ControlLeft", label: "LCtrl", scan_code: 0x1d, extended: false },
  { code: "ControlRight", label: "RCtrl", scan_code: 0x1d, extended: true },
  { code: "AltLeft", label: "LAlt", scan_code: 0x38, extended: false },
  { code: "AltRight", label: "RAlt", scan_code: 0x38, extended: true },
  { code: "Space", label: "Space", scan_code: 0x39, extended: false },
  { code: "Enter", label: "Enter", scan_code: 0x1c, extended: false },
  { code: "Backspace", label: "Backspace", scan_code: 0x0e, extended: false },
  // PuntuaciÃ³n comÃºn
  { code: "Minus", label: "-", scan_code: 0x0c, extended: false },
  { code: "Equal", label: "=", scan_code: 0x0d, extended: false },
  { code: "BracketLeft", label: "[", scan_code: 0x1a, extended: false },
  { code: "BracketRight", label: "]", scan_code: 0x1b, extended: false },
  { code: "Backslash", label: "\\", scan_code: 0x2b, extended: false },
  { code: "Semicolon", label: ";", scan_code: 0x27, extended: false },
  { code: "Quote", label: "'", scan_code: 0x28, extended: false },
  { code: "Backquote", label: "`", scan_code: 0x29, extended: false },
  { code: "Comma", label: ",", scan_code: 0x33, extended: false },
  { code: "Period", label: ".", scan_code: 0x34, extended: false },
  { code: "Slash", label: "/", scan_code: 0x35, extended: false },
  // NavegaciÃ³n extendida
  { code: "Insert", label: "Insert", scan_code: 0x52, extended: true },
  { code: "Delete", label: "Delete", scan_code: 0x53, extended: true },
  { code: "Home", label: "Home", scan_code: 0x47, extended: true },
  { code: "End", label: "End", scan_code: 0x4f, extended: true },
  { code: "PageUp", label: "PageUp", scan_code: 0x49, extended: true },
  { code: "PageDown", label: "PageDown", scan_code: 0x51, extended: true },
  // Flechas extendidas
  { code: "ArrowUp", label: "ArrowUp", scan_code: 0x48, extended: true },
  { code: "ArrowDown", label: "ArrowDown", scan_code: 0x50, extended: true },
  { code: "ArrowLeft", label: "ArrowLeft", scan_code: 0x4b, extended: true },
  { code: "ArrowRight", label: "ArrowRight", scan_code: 0x4d, extended: true },
  // Numpad
  { code: "Numpad0", label: "Num 0", scan_code: 0x52, extended: false },
  { code: "Numpad1", label: "Num 1", scan_code: 0x4f, extended: false },
  { code: "Numpad2", label: "Num 2", scan_code: 0x50, extended: false },
  { code: "Numpad3", label: "Num 3", scan_code: 0x51, extended: false },
  { code: "Numpad4", label: "Num 4", scan_code: 0x4b, extended: false },
  { code: "Numpad5", label: "Num 5", scan_code: 0x4c, extended: false },
  { code: "Numpad6", label: "Num 6", scan_code: 0x4d, extended: false },
  { code: "Numpad7", label: "Num 7", scan_code: 0x47, extended: false },
  { code: "Numpad8", label: "Num 8", scan_code: 0x48, extended: false },
  { code: "Numpad9", label: "Num 9", scan_code: 0x49, extended: false },
  { code: "NumpadEnter", label: "Num Enter", scan_code: 0x1c, extended: true },
  { code: "NumpadAdd", label: "Num +", scan_code: 0x4e, extended: false },
  { code: "NumpadSubtract", label: "Num -", scan_code: 0x4a, extended: false },
  { code: "NumpadMultiply", label: "Num *", scan_code: 0x37, extended: false },
  { code: "NumpadDivide", label: "Num /", scan_code: 0x35, extended: true },
  { code: "NumpadDecimal", label: "Num .", scan_code: 0x53, extended: false },
];

const BY_DOM_CODE = new Map<string, ScanCodeEntry>(
  SCAN_CODE_ENTRIES.map((entry) => [entry.code, entry]),
);

const BY_SCAN_KEY = new Map<string, ScanCodeEntry>(
  SCAN_CODE_ENTRIES.map((entry) => [`${entry.scan_code}:${entry.extended ? 1 : 0}`, entry]),
);

export function codeToScanCode(code: string): ScanCodeEntry | null {
  return BY_DOM_CODE.get(code) ?? null;
}

export function formatScanCode(scan_code: number, extended: boolean): string {
  const entry = BY_SCAN_KEY.get(`${scan_code}:${extended ? 1 : 0}`);
  if (entry) return entry.label;
  const hex = `0x${scan_code.toString(16).toUpperCase().padStart(2, "0")}`;
  return extended ? `${hex} (Ext)` : hex;
}

export function isSameBindTarget(a: BindTarget | undefined, b: BindTarget | undefined): boolean {
  return JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
}

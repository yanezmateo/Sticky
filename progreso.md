# DriftZero — Bitácora de Progreso entre Fases

> **Regla:** cada agente, al terminar su fase, **añade su sección al FINAL de este archivo** (Fase N) con: qué hizo, decisiones, desviaciones de la spec, problemas conocidos y avisos para el siguiente agente. Lee todo este archivo antes de empezar.

---

## Estado global

| Fase | Estado |
| --- | --- |
| 0 — Scaffolding | ✅ Completada |
| 1 — HID DualSense | ✅ Completada (tests OK; falta prueba manual con hardware en Fase 3) |
| 2 — Schema + DSP + Calibración | ✅ Completada (36 tests OK) |
| 3 — Drivers, Engine, Telemetría | ✅ Completada (64 tests OK; falta prueba manual con hardware/ViGEmBus/HidHide) |
| 4 — Remap, Macros, Perfiles, Watcher | ✅ Completada (82 tests totales OK tras revisión en Fase 5; falta prueba manual en Notepad/ventanas) |
| 5 — Frontend | ✅ Completada (tsc + vite build + 83 tests Rust OK; falta prueba visual en `npm run tauri dev`) |
| 6 — Tray, Autostart, NSIS | ✅ Completada (85 tests + tsc + tauri build OK; falta prueba manual del instalador) |

---

## Fase 0 — Scaffolding y Setup de Entorno

### Qué se hizo
- Proyecto Tauri v2 + React 19 + TS + Vite 7 + Tailwind v4 (`@tailwindcss/vite`) creado **a mano** (sin `create-tauri-app`) en la raíz `Drift/`.
- `src-tauri/Cargo.toml` con todas las deps de la Sección 2. Crate lib: `driftzero_lib` (`main.rs` llama a `driftzero_lib::run()`).
- `tauri.conf.json` (1180x760, mín 980x640, NSIS), `capabilities/default.json` (ACL: core, autostart, dialog, opener, notification), iconos generados con `tauri icon` desde `app-icon.png` (placeholder cian, reemplazable).
- `src/index.css` con `@custom-variant dark (&:where(.dark, .dark *));`. `<html class="dark">` por defecto en `index.html`.
- Estructura completa de carpetas de la Sección 4 con **stubs de un solo comentario** (`//! ... (Fase N)`). Los `mod.rs` ya declaran sus submódulos (`pub mod ...`), y `lib.rs` declara todos los módulos.

### Verificación (todo verde)
- `cargo check --manifest-path src-tauri/Cargo.toml` OK (12 warnings "unused dependency": normales hasta que se usen las deps).
- `npm run build` OK, `npx tsc --noEmit` OK.

### Avisos para el agente de la Fase 1
1. **Entorno:** Rust (1.100.1, msvc) y VS 2022 Build Tools (C++) se instalaron con winget durante la Fase 0. `cargo` puede **no estar en el PATH** de terminales ya abiertas; en PowerShell usar `$env:Path += ";$env:USERPROFILE\.cargo\bin"` antes de invocar cargo.
2. **Shell:** Windows PowerShell 5.1 (sin `&&`/`||`). Stderr de cargo/npm puede marcar el comando con exit 1 aunque el resultado sea OK al usar `| Select-Object`; revisa la línea `Finished` / el `$LASTEXITCODE` real.
3. **Primera compilación lenta** (~1 min de `cargo check`; `cargo test` compila más). Usar `NotificationTimeoutSeconds` alto.
4. **Stubs a reemplazar, no duplicar:** `hid/dualsense.rs`, `hid/output.rs` ya existen y están declarados en `hid/mod.rs`. No crear archivos paralelos. Solo hay comentarios; sobrescribirlos es seguro.
5. **Dependencias ya en Cargo.toml:** `hidapi` (v2, `default-features = false`, feature `windows-native`), `crc32fast`, `thiserror`, `tracing`. No hace falta tocar Cargo.toml para la Fase 1; si añades algo, anótalo aquí. `vigem-rust = "0.2"` resolvió (v0.2.1) pero **su API no se ha usado aún**: verificar sus tipos reales en Fase 3 en lugar de asumir los de la spec.
6. **`lib.rs`** solo tiene `tauri::Builder::default().run(generate_context!())`. Ningún plugin registrado (se hace en Fase 6; el single-instance debe ir primero). Las capabilities referencian plugins no registrados: no da error de build.
7. **`InputButton`** (con `COUNT`, botones Edge) se define en Fase 2 (`profiles/schema.rs`). Si la Fase 1 necesita representar botones, usar una máscara de bits/`struct` propia en `hid/dualsense.rs` y dejar la conversión a `InputButton` para fases posteriores; no definir `InputButton` en `hid/`.
8. Los tests de la Fase 1 deben nombrarse bajo `hid::` (`cargo test --manifest-path src-tauri/Cargo.toml hid::`).
9. `app-icon.png` en la raíz es solo la fuente de iconos; no es parte del bundle.
10. Frontend: `src/App.tsx` es un stub; `useI18n` acepta `lang` fijo `"es"` hasta la Fase 5. No tocar frontend en Fase 1.

---

## Fase 1 — HID DualSense + Parser USB/BT + Output LED/Vibración

### Qué se hizo
- `hid/dualsense.rs` y `hid/output.rs` reescritos (eran stubs). `hid/mod.rs` y `Cargo.toml` sin cambios.
- **API pública para Fase 3:**
  - `dualsense`: `discover(&HidApi) -> Vec<Candidate>`, `pick_preferred`, `DualSense::open(&api,&cand)`, `read_input(timeout_ms) -> Result<Option<InputState>>`, `send_output(&OutputState)`, `parse_input(&[u8], is_edge)`, `Transport`, `Battery`, `ChargeStatus`, `DualSenseError`.
  - `output`: `OutputState { lightbar:[u8;3], player_leds, rumble_right, rumble_left }`, `build_usb_report`, `build_bt_report`, `fill_output_common`, `OutputLimiter` (solo cambios, ~60 Hz; `invalidate()` tras reconexión).
- Parser zero-alloc: helper `parse_common` (USB `&buf[1..]`, BT `&buf[2..]`). Output BT: `seq_tag` `[1]`, `DS_OUTPUT_TAG=0x10` `[2]`, bloque común `[3..50]` (+2), CRC-32 con prefijo `0xA2` en `[74..78]` LE. USB `0x02` con `lightbar_setup=0x02` en `[42]`.

### Decisiones / desviaciones
- Botones = máscara `u32` (`dualsense::btn::*`), **no** `InputButton`. Fase 3/4 debe mapear máscara → `InputButton` (tabla fija, sin heap). `btn::*` no incluye ejes L2/R2 (están en `InputState.l2/r2`).
- Botones Edge solo se activan si PID = `0x0DF2`.
- Transporte por path (`bth` / GUID `00001124-...`); confirmación por Report ID. `pick_preferred` prioriza USB y **no** compara serial (asume un mando).
- BT: `open` lee Feature `0x05` y reintenta una vez hasta recibir `0x31`; si no, `BluetoothNotExtended`.
- Batería: nibble alto `>2` → `ChargeStatus::Error` (sin pánico); `Full` fuerza 100%.
- Si BT entrega reporte corto `0x01` de 10 B, `parse_input` devuelve `ShortBluetoothReport` (el engine puede reintentar activación).
- Valid flags de salida fijas: `0x03` y `0x04|0x10` (siempre escribe LED + player LEDs + rumble); el estado a enviar debe ser siempre completo.

### Verificación
- `cargo test --manifest-path src-tauri/Cargo.toml hid::` → **15 passed, 0 failed** (el exit 1 de PowerShell es solo stderr de cargo).
- `cargo check` exit 0 (solo warnings de deps sin usar).

### Pendiente / avisos para Fase 3
- **Sin probar con hardware real**: los tests usan buffers sintéticos. Validar offsets, lectura BT, LED, vibración y paddles Edge cuando exista el engine.
- `read_input` usa `read_timeout`; el engine debe llamarlo con ~4 ms y no hacer `sleep`.
- `send_output` hace I/O: llamarlo solo si `OutputLimiter::should_send` devuelve `true`.
- Al reconectar, crear un `DualSense` nuevo y llamar `limiter.invalidate()`.

<!-- Añade aquí abajo la sección "Fase 2", "Fase 3", ... -->

## Fase 2 — Schema de Perfiles, DSP Anti-Drift y Analizador de Calibración

### Qué se hizo
- profiles/schema.rs: OutputMode, DeadzoneMode, StickConfig, TriggerConfig (todos Copy, con Default), InputButton (23 botones incl. Edge; COUNT, ALL, index()), MouseBtn, BindTarget, MacroMode, MacroAction, MacroStep, MacroDef, Profile (+Default), y base de CompiledProfile (Copy, inds: [CompiledBind; COUNT], CompiledBind enum Copy con Macro(usize)).
- dsp/stick.rs: process_stick(raw_x, raw_y, &StickConfig, &mut StickFilterState, dt) -> (f32, f32), 
ormalize, pasos 1-5 de la spec (reset de prev en deadzone, EMA invariante a frecuencia, snap-to-zero, gamma + anti-deadzone). Salida con +Y abajo (invertir Y para X360 en Fase 3).
- dsp/trigger.rs: process_trigger(raw, &TriggerConfig) -> (u8, bool).
- calibration/analyzer.rs: nalyze_rest, is_near_center, esidual_center, nalyze_hysteresis, nalyze_circularity (36 sectores), diagnose (recommended_dz, modo sugerido, salud), classify_health. Tipos serializables (RestResult, HysteresisResult, CircularityResult, StickDiagnosis, StickHealth).

### Decisiones / desviaciones
- MacroAction añade variante Delay (spec lo menciona); MacroMode es Copy.
- CompiledProfile solo tiene la tabla de binds en Passthrough; la compilación Profile -> CompiledProfile (remaps/macros) queda para Fase 4. AppSettings NO se definió aún (Fase 4, store.rs).
- CircularityResult.r_max es Vec<f32> (serde no soporta [f32; 36]); no es hot loop.
- Circularidad sin sectores visitados devuelve 100.0 % y sectors_visited = 0.
- Snap-to-zero se aplica siempre (no solo con jitter activo).
- La máquina de estados del wizard (tiempos 3 s/0.5 s/5 s) NO se implementó; el analizador solo calcula sobre buffers de muestras.

### Verificación
- cargo test --manifest-path src-tauri/Cargo.toml -- dsp:: calibration:: profiles:: → **36 passed, 0 failed**. (Cargo solo admite un filtro posicional: los demás van tras --.)

### Avisos para Fase 3
- Reutilizar profiles::schema::*; no duplicar tipos. Mapear máscara hid::dualsense::btn::* → InputButton::index().
- dt para process_stick = tiempo real entre paquetes (Instant), un StickFilterState por stick.

---

## Fase 3 — Drivers (ViGEmBus/HidHide), Engine Loop y Telemetría 60 Hz

### Qué se hizo
- `drivers/detector.rs`: `DriverStatus` y `detect_drivers()` vía Win32 SCM (`OpenSCManagerW`, `OpenServiceW`, `QueryServiceStatus`) para `ViGEmBus` (con fallback `vigem_rust::Client::connect()`) e `HidHide` + búsqueda de `HidHideCLI.exe` en rutas estándar.
- `drivers/hidhide.rs`: `HidHideManager`, `HidHideGuard`, `HidHideStatus`, `HidHideError`.
  - Conversión obligatoria de *Device Interface Path* (`\\?\hid#...#{guid}`) a PnP `deviceInstancePath` (`interface_path_to_instance_path`, preservando el GUID de servicio BT `{00001124-...}`) + parser recursivo de `HidHideCLI.exe --dev-gaming` (`parse_dev_gaming_json`) y `--dev-list`.
  - Ejecución con `CREATE_NO_WINDOW` y elevación UAC agrupada en una sola llamada PowerShell (`-EncodedCommand`) si se recibe acceso denegado.
  - Whitelist (`--app-reg`) **siempre antes** de `--dev-hide` / `--cloak-on`, aviso de procesos ya abiertos (`ALREADY_OPEN_WARNING`), `hidhide_active.lock` en `%APPDATA%\DriftZero\`, recuperación automática de sesiones sucias al iniciar, `install_panic_hook`, `Drop` en `HidHideGuard` y `emergency_unhide_all()`.
- `output/vigem.rs`: `VirtualController` con **`vigem-rust` 0.2.1**, soporte dinámico `OutputMode::Xbox360` / `OutputMode::DualShock4`, **Rumble Passthrough** lock-free vía `RumbleState` (`AtomicU16`), `hid_buttons_to_input_mask` (23 botones incl. Edge), `build_x360_report` (**invierte Y** para XInput) y `build_ds4_report` (NO invierte Y).
- `engine.rs`:
  - Hilo `driftzero-engine` con prioridad `THREAD_PRIORITY_HIGHEST`, lectura lock-free de `ArcSwap<CompiledProfile>`, `HotSnapshot` (`Copy`, cero `String` en el hot loop), medición real de `polling_hz` en ventanas de 250 ms y `OutputLimiter` (<= 60 Hz y solo ante cambios).
  - HidHide desacoplado a un worker separado (`driftzero-hidhide-worker`) vía `try_send`.
  - `apply_compiled_binds` básico (`Passthrough`, `Gamepad`, `Disabled`) con coherencia analógica/digital en `L2Click`/`R2Click`.
  - **Modo Demo / Simulador de Drift** (250 Hz en Rust usando `dsp::stick::process_stick` / `process_trigger` reales; no inyecta al mando virtual).
  - Hook de calibración (`crossbeam_channel::bounded(1024)` + `AtomicBool`).
  - Hilo `driftzero-telemetry` a ~60 Hz vía Tauri `Channel<TelemetryFrame>`, pausado cuando `window_visible == false`.
- `commands.rs` y `lib.rs`: `AppState`, `compile_profile_basic`, 12 commands Tauri iniciales (`subscribe_telemetry`, `get_telemetry_snapshot`, `get_active_profile`, `update_active_profile`, `set_correction_enabled`, `set_output_mode`, `set_led_color`, `test_vibration`, `set_demo_mode`, `get_driver_status`, `set_hidhide_cloaking`, `hidhide_emergency_unhide`), `on_window_event` para visibilidad, panic hook + recuperación HidHide al iniciar y `RunEvent::ExitRequested` / `Exit` para apagar engine y restaurar HidHide.

### Decisiones / desviaciones
- `tracing_subscriber::EnvFilter` no estaba habilitado en features de `Cargo.toml`; se usó `.with_max_level(tracing::Level::INFO)` sin modificar `Cargo.toml`.
- `Cargo.toml` no fue modificado; los 5 warnings restantes son los `tauri-plugin-*` aún no registrados (Fase 6).
- `Key`, `Mouse` y `Macro` en `CompiledBind` se dejaron como no-op limpios en `apply_compiled_binds` para la Fase 4 (`sendinput.rs` y `macros/runner.rs`).
- El `HidHideCLI` no estaba instalado en esta máquina durante la implementación; los formatos JSON/CLI se verificaron contra documentación oficial de HidHide y pruebas unitarias.

### Verificación
- `cargo check --manifest-path src-tauri/Cargo.toml` → exit `0` (solo 5 warnings de plugins aún sin usar de Fase 6).
- `cargo test --manifest-path src-tauri/Cargo.toml` → **64 passed, 0 failed** (incluyendo 13 tests nuevos de Fase 3: `hidhide`, `vigem`, `engine`).
- `npx tsc --noEmit` → exit `0`.
- `npm run build` → exit `0`.

### Avisos para Fase 4
- Completar `Profile -> CompiledProfile` en `profiles/schema.rs` o `profiles/store.rs` reemplazando/ampliando `compile_profile_basic` en `commands.rs`.
- Conectar `sendinput.rs` y `macros/runner.rs` en `apply_compiled_binds` (en `engine.rs`), asegurando `runner.reset()` al pausar, cambiar de perfil o desconectar el mando.
- `AppState` ya usa `Mutex<Profile>` solo para comandos UI y `Arc<ArcSwap<CompiledProfile>>` para el hot loop.
- No se implementó `watcher.rs` ni `store.rs` (siguen como stubs para Fase 4).

---

## Fase 4 — Remapeo, Macros, Perfiles JSON y Watcher de `.exe`

### Qué se hizo
- `profiles/schema.rs`:
  - `MacroAction` y `MacroStep` ahora son `Copy`. `CompiledProfile` sigue siendo `Copy`.
  - Añadidos `CompiledMacroTarget` (`Copy`), `CompiledMacro` (`steps: Box<[MacroStep]>`), `RuntimeConfig` (`profile_id`, `revision`, `profile`, `macros`).
  - Implementados `compile_profile(&Profile) -> CompiledProfile` y `compile_runtime_config(&Profile, revision) -> RuntimeConfig` (resuelve remaps a tabla fija `[CompiledBind; InputButton::COUNT]`, `macro_id` → índice `usize`, fallback a `Passthrough` si no existe, clamp de `Turbo.hz` a `5..=30`, descarta macros recursivos en `Turbo`/`Toggle`).
  - Añadidos `AppSettings`, `ThemeMode` y `TrayNotificationMode` (con `#[serde(default)]`) para `settings.json`.
- `output/sendinput.rs`:
  - `UIPI_WARNING` documentando ejecución `asInvoker` y bloqueo de `SendInput` hacia ventanas elevadas.
  - Cola fija en stack `KbmEventQueue` (`MAX_KBM_EVENTS = 64`), `KbmEvent` (`Copy`), `DirectKbmTracker` con conteo por referencia para teclas/botones compartidos y `release_all()` idempotente.
  - `build_win32_input()` y `send_kbm_events()` usando `SendInput` con `KEYEVENTF_SCANCODE` (`wVk = 0`, `KEYEVENTF_EXTENDEDKEY` cuando corresponde) y flags de mouse incl. `X1`/`X2`.
  - Tabla `SCAN_CODE_TABLE` + `lookup_scan_code` / `scan_code_name` (Set 1 US).
- `macros/runner.rs`:
  - `MacroRunner` no bloqueante y zero-alloc (`[MacroSlot; InputButton::COUNT]`, `MAX_SEQ_HELD_KEYS = 16`).
  - Modos `Turbo` (`half_period = 1 / (2 * hz)`, clamp `5..=30`), `Toggle` (flanco de subida) y `Sequence` (`Instant`, pasos con `delay_ms == 0` y `> 0`, limpieza automática al terminar).
  - Coherencia analógica/digital `L2Click`/`R2Click` (`out_l2`/`out_r2 = 255`) también desde macros.
  - `reset()` libera de forma garantizada teclas y botones de mouse retenidos usando el estado guardado en cada slot.
- `profiles/store.rs`:
  - `ProfileStore` con persistencia JSON atómica (`.tmp` + `rename`) en `%APPDATA%\DriftZero\profiles.json` y `settings.json`, backup `.bak` si un archivo está corrupto.
  - Perfiles por defecto: `Default` (Xbox 360), `FPS Precisión` (gamma 1.6 + Hair-Trigger), `PlayStation (DS4)`.
  - Invariante de ≥ 1 perfil y exactamente 1 con `is_default = true`; CRUD completo (`upsert_profile`, `duplicate_profile`, `delete_profile`, `set_default_profile`, `find_by_exe` case-insensitive con `normalize_exe_name`, `update_settings`).
- `profiles/watcher.rs`:
  - `get_foreground_exe_name()` vía Win32 (`GetForegroundWindow` → `GetWindowThreadProcessId` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `QueryFullProcessImageNameW` → `CloseHandle`).
  - `resolve_auto_switch_target()` (pura y testeable): ignora `driftzero.exe`, `None` y cuando `auto_switch_enabled == false`; revierte al perfil por defecto en `.exe` no vinculados.
  - `WatcherHandle` cada `500 ms` con `recv_timeout`, publica `RuntimeConfig` vía `ArcSwap`, envía `EngineCmd::ForceOutputRefresh` y emite evento Tauri `"profile-switched"`.
- `engine.rs`, `commands.rs`, `lib.rs`:
  - Engine migrado de `ArcSwap<CompiledProfile>` a `ArcSwap<RuntimeConfig>` con `DirectKbmTracker`, `MacroRunner`, `KbmEventQueue`, avance de macros en timeout `Ok(None)` de 4 ms y liberación segura ante cambio de `revision`, pausa, modo Demo, desconexión HID y cierre.
  - Corregido `compute_lightbar` en timeout `Ok(None)` para usar `last_battery_percent` en lugar de `100` fijo.
  - Reemplazado `compile_profile_basic` por `compile_runtime_config`.
  - Nuevos commands Tauri: `list_profiles`, `select_profile`, `save_profile`, `duplicate_profile`, `delete_profile`, `set_default_profile`, `get_settings`, `update_settings`, `get_foreground_exe`, `get_uipi_warning`.
  - `WatcherHandle` iniciado en `.setup()` con `AppHandle` y detenido en `RunEvent::ExitRequested | RunEvent::Exit` antes de apagar el Engine y restaurar HidHide.

### Decisiones / desviaciones
- `AppState.watcher` se almacena como `Mutex<Option<WatcherHandle>>` porque `AppState` se gestiona antes de `.setup()` donde recién está disponible `AppHandle`.
- En tests unitarios de `profiles::store`, el directorio temporal se crea bajo `src-tauri/target/driftzero_store_tests/` (eliminado al final de cada test) en vez de `std::env::temp_dir()`, ya que el sandbox de Windows denegó acceso a `%TEMP%`.
- `Cargo.toml` no fue modificado; se mantienen únicamente los 5 warnings de plugins de Fase 6 aún sin registrar.

### Verificación
- `cargo check --manifest-path src-tauri/Cargo.toml` → exit `0` (`CHECK_EXIT=0`, 5 warnings esperados de plugins de Fase 6).
- `cargo test --manifest-path src-tauri/Cargo.toml -- macros:: profiles::` → **16 passed, 0 failed** (`PHASE_TEST_EXIT=0`).
- `cargo test --manifest-path src-tauri/Cargo.toml` → **81 passed, 0 failed** (`ALL_TEST_EXIT=0`, incluyendo 17 tests nuevos de Fase 4: `schema`, `sendinput`, `runner`, `store`, `watcher`).

### Avisos para Fase 5 (Frontend)
- Usar los commands ya registrados en `lib.rs` (incl. `list_profiles`, `select_profile`, `save_profile`, `duplicate_profile`, `delete_profile`, `set_default_profile`, `get_settings`, `update_settings`, `get_foreground_exe`, `get_uipi_warning`).
- Escuchar el evento `"profile-switched"` (payload: `profile_id: string`) para reflejar cambios automáticos hechos por el Watcher.
- Mostrar `get_uipi_warning()` en la pestaña *Binds y Macros*.
- `settings.json` ya persiste `theme` (`"dark" | "light" | "system"`), `language` (`"es" | "en"`), `auto_switch_enabled`, `minimize_to_tray_on_close`, `tray_notification_mode`, `start_with_windows`, `start_minimized`, `auto_hide_dualsense` y `active_profile_id`.
- No se implementó frontend ni `tray.rs` (Fases 5 y 6).

---

## Fase 5 — Frontend React + Tailwind v4 + Visualizadores `<canvas>` (y auditoría de Fase 4)

### Correcciones aplicadas tras auditar Fase 4
- `src-tauri/src/engine.rs`:
  - Unificado el manejo de `EngineCmd` mediante `pending_cmd: Option<EngineCmd>` en el bucle principal; los `recv_timeout` de `if demo_mode` e `if device.is_none()` ya no omiten `release_all_virtual_inputs`, `virtual_pad.disconnect()`, reset de filtros ni `HidHideEvent::Unhide`.
  - Añadido `raw_buttons: u32` (`Copy`, zero-alloc) a `HotSnapshot` y `TelemetryFrame` para que el diagrama DualSense y los indicadores de `BindsMacrosPage` reflejen botones físicos reales incluso cuando están remapeados o deshabilitados.
  - Añadidos métodos reutilizables `start_calibration_capture()`, `stop_calibration_capture()` y `drain_calibration_samples()` en `EngineHandle` (sin consumir `calibration_rx` con `.take()`).
- `src-tauri/src/profiles/watcher.rs`:
  - Corregido `resolve_auto_switch_target`: cuando el proceso en primer plano no está vinculado a ningún perfil, solo revierte al perfil `is_default` si el perfil activo actual tenía `linked_exes` (o si ya no existe). Los perfiles generales/manuales sin `linked_exes` ya no se sobrescriben al cambiar a apps como Chrome o Notepad.
  - Añadido test `keeps_manual_unlinked_profile_on_unlinked_exe`.
- `src-tauri/src/commands.rs` y `src-tauri/src/lib.rs`:
  - Expuestos 5 commands de calibración conectados a `calibration::analyzer`: `start_calibration_capture`, `stop_calibration_capture`, `drain_calibration_samples`, `analyze_calibration_rest`, `analyze_calibration_full` (+ `StickSide`, `CalibrationReport`).
  - Registrados `tauri_plugin_opener::init()` y `tauri_plugin_dialog::init()` (usados por `DriverBanner.tsx` y selector `.exe` en `ProfilesSettingsPage.tsx`). No se tocó `tray.rs` ni se registraron plugins exclusivos de Fase 6 (`single-instance`, `autostart`, `notification`).

### Qué se hizo en Frontend (Fase 5)
- `src/types/protocol.ts`: espejo exacto de structs Serde Rust, los 23 `InputButton` en el orden exacto de `InputButton::ALL`, metadatos PS/Xbox, `DEFAULT_TELEMETRY_FRAME` y tabla completa IBM PC Set 1 (`SCAN_CODE_ENTRIES`, `codeToScanCode`, `formatScanCode`).
- `src/i18n/index.ts`, `src/i18n/es.json`, `src/i18n/en.json`: `I18nProvider` y `useI18n()` con diccionarios completos ES/EN (Español por defecto).
- `src/index.css`: mantenido `@custom-variant dark (&:where(.dark, .dark *));` + estilos pulidos de scrollbars y sliders para modo claro/oscuro.
- `src/hooks/`:
  - `useTelemetry.ts`: suscripción a `Channel<TelemetryFrame>` guardando frames en `telemetryRef.current` sin `setState` por frame; estado ligero `status` con throttle de ~250 ms para `polling_hz`.
  - `useProfiles.ts`: carga paralela (`Promise.all`), listener `"profile-switched"`, tema `dark`/`light`/`system` con `resolvedTheme`, debounce de 80 ms al mover sliders y CRUD completo.
  - `useDrivers.ts`: `get_driver_status`, `set_hidhide_cloaking`, `hidhide_emergency_unhide`.
- `src/canvas/`:
  - `StickVisualizer.tsx`: `<canvas>` DPR-aware con `ResizeObserver`, modos `raw`/`corrected`/`overlay`, estela en `Float32Array` circular (cero GC), deadzone radial/elíptica, anillo `outer_deadzone`, cruz de centro calibrado y actualización de coordenadas por refs DOM.
  - `CurveEditor.tsx`: gráfico interactivo para ajustar `response_gamma` arrastrando verticalmente, banda de deadzone, línea de `anti_deadzone` y punto vivo desde `telemetryRef`.
  - `DriftTestArena.tsx`: simulador 2D Antes vs. Después con mira roja (sin corrección) vs cian (con DriftZero), botón *Mantener para ver SIN corrección*, contador de deriva evitada por ref DOM, *Resetear posición* y toggle de Modo Demo.
- `src/components/`:
  - `Sidebar.tsx` (indicador deslizante `layoutId="active-nav"` respetando `useReducedMotion()`), `DriverBanner.tsx` (enlaces oficiales vía `@tauri-apps/plugin-opener` + re-comprobación + restauración de sesión sucia), `TriggerBar.tsx` (60 fps por refs DOM), `ButtonPicker.tsx` (modal con captura de scan code en vivo), `DualSenseDiagram.tsx` (SVG interactivo de los 23 botones incl. Edge + sticks crudo/corregido/superpuesto + L2/R2 en `requestAnimationFrame`).
- `src/pages/` y `src/App.tsx`:
  - `DashboardPage.tsx`, `CalibrationPage.tsx` (wizard 3 pasos + gráfico polar 36 sectores + diagnóstico y aplicar a perfil actual/todos), `SticksTriggersPage.tsx`, `BindsMacrosPage.tsx` (aviso UIPI real + 23 botones con indicador vivo + editor Sequence/Turbo/Toggle), `ProfilesSettingsPage.tsx` (CRUD perfiles + `.exe` con `@tauri-apps/plugin-dialog` + LED RGB/vibración + HidHide + preferencias tema/idioma/tray/autostart).

### Decisiones / desviaciones
- En el entorno sandbox de Windows, `vite build` falló la primera vez al intentar borrar un archivo temporal de esbuild en `AppData\Local\Temp` (`Access is denied`); al redirigir `$env:TEMP` / `$env:TMP` temporalmente al workspace compiló limpio en 3.26 s.
- `BindsMacrosPage` permite añadir pasos `PressKey`/`ReleaseKey` (default `Space`) y editar `delay_ms` / reordenar; la captura de tecla en vivo está en `ButtonPicker` (para remapeo y target de Turbo/Toggle).
- El aviso de Vite sobre chunk > 500 kB (`index-fw_5lgQI.js` 519.11 kB, 152.86 kB gzip) es solo informativo por incluir `framer-motion` + `lucide-react` + 5 vistas en un bundle; no es un error.

### Verificación
- `cargo check --manifest-path src-tauri/Cargo.toml` → `CHECK_EXIT=0` (solo 3 warnings esperados de plugins de Fase 6: `autostart`, `notification`, `single-instance`).
- `cargo test --manifest-path src-tauri/Cargo.toml` → **82 passed, 0 failed** (`TEST_EXIT=0`).
- `npx tsc --noEmit` → `TSC_EXIT=0`.
- `npm run build` (con `TEMP`/`TMP` dentro del workspace) → `BUILD_EXIT=0` (`dist/assets/index-fw_5lgQI.js` 519.11 kB, `dist/assets/index-DH9icGZY.css` 47.56 kB).

### Avisos para Fase 6 (System Tray, Autostart, NSIS)
- **Fallback automático ante `Acceso denegado (os error 5)` en `%APPDATA%`/`%LOCALAPPDATA%`:**
  - `profiles/store.rs`: `is_dir_writable()` + `config_dir()` cacheado (`OnceLock`) usa `%APPDATA%\DriftZero` cuando es escribible y cae a `<dir_del_exe>\driftzero-data` (o `.\.driftzero-data`) si no lo es. `hidhide::appdata_dir()` delega a `profiles::store::config_dir()`.
  - `tauri.conf.json`: la ventana `"main"` tiene `"create": false` para instanciarse en `.setup()` de `lib.rs` (si `%LOCALAPPDATA%` no es escribible, pasa `.data_directory(config_dir().join("webview2"))`). **Preservar** esa lógica al añadir `start_minimized` / System Tray en Fase 6.
- Los ajustes `start_with_windows`, `start_minimized`, `minimize_to_tray_on_close`, `tray_notification_mode` y `tray_notification_shown` ya están persistidos en `settings.json` y expuestos desde `ProfilesSettingsPage.tsx`.
- Falta implementar `src-tauri/src/tray.rs`, interceptar `CloseRequested` con `api.prevent_close()` + `tauri-plugin-notification`, registrar `tauri-plugin-single-instance` como **primer plugin** en `lib.rs`, integrar `tauri-plugin-autostart` y generar el instalador NSIS (`npm run tauri build`).
- Los 3 warnings restantes de `Cargo.toml` (`tauri-plugin-autostart`, `tauri-plugin-notification`, `tauri-plugin-single-instance`) desaparecerán automáticamente en Fase 6.


---

## Fase 6 — System Tray, Autostart, NSIS

### Qué se hizo
- tray.rs: icono + menú (Abrir, Activar/Pausar corrección, Cambiar perfil [submenú con check], Desocultar mandos, Salir), ES/EN según settings.language, clic izquierdo abre ventana, refresh_menu(), on_close_requested() (prevent_close + hide + telemetría pausada + notificación según tray_notification_mode; si minimize_to_tray_on_close=false deja cerrar).
- lib.rs: single-instance como PRIMER plugin, autostart (arg --minimized), notification; shutdown_app() idempotente (Salir del tray y ExitRequested/Exit); ventana oculta al inicio si start_minimized o --minimized.
- commands.rs: AppState.correction_enabled (AtomicBool), select_profile_inner / emergency_unhide_inner compartidos con el tray, update_settings sincroniza autostart con start_with_windows, comandos de perfiles refrescan el menú.
- i18n: descripciones de autostart/tray actualizadas. tauri.conf.json ya tenía la config NSIS de la spec (sin cambios).

### Verificación
- cargo check OK (0 warnings); cargo test 85 passed; npx tsc OK; npm run tauri build OK -> src-tauri/target/release/bundle/nsis/DriftZero_1.0.0_x64-setup.exe (2.65 MiB).

### Pendiente
- Prueba manual del instalador, tray, notificación, autostart y cierre limpio con HidHide. Evento 'correction-changed' se emite desde el tray pero la UI aún no lo escucha (usa telemetría).

---

## Correcciones Post-Entrega — Calibración, Enlaces Oficiales e Instalador Automático de Drivers

### Qué se hizo
- **Calibración y detección HID:**
  - `src-tauri/src/hid/dualsense.rs`: añadido `ordered_candidates()` (USB primero, luego BT) manteniendo `pick_preferred()`.
  - `src-tauri/src/engine.rs`: fallback al siguiente candidato DualSense si el primero falla al abrir, y aumento de `CALIBRATION_QUEUE_CAP` a `4096`.
  - `src-tauri/src/calibration/analyzer.rs`: corregida inicialización de `min_x/max_x/min_y/max_y` en `analyze_circularity()` para no clavar `0.0` cuando todas las muestras están de un mismo lado.
  - `src/pages/CalibrationPage.tsx`: eliminada carrera async con `inFlightRef` y refs sincronizados (poll 50 ms), proyección de histéresis ajustada por offset con umbrales `0.60`/`0.48` y subfase `wait_release` antes de medir retorno, visualización en vivo a 60 fps (`LiveStickCanvas` y cursor vivo sobre `CircularityCanvas`), detección de stick equivocado con botón de cambio/reinicio y advertencia visible de calibración incompleta si `sectors_visited < 12`.
- **Instalación automática en 1 clic y enlaces externos fiables:**
  - `src-tauri/src/drivers/installer.rs` (exportado en `drivers/mod.rs`): descarga e instala automáticamente ViGEmBus y/o HidHide desde releases oficiales de GitHub (con fallback fijo y validación PE `MZ` + tamaño mínimo) en un único prompt UAC elevado (`/exenoui /qn /norestart` con reintento interactivo si hace falta), reutilizando `ps_single_quote` y `encode_utf16le_base64` de `hidhide.rs`.
  - `src-tauri/src/commands.rs` y `lib.rs`: expuestos `open_external_url` (validación de URL oficial + `plugin-opener` + fallback Windows `cmd /C start`) e `install_drivers` (progreso por evento `"driver-install-progress"`).
  - `src/hooks/useDrivers.ts`, `src/components/DriverBanner.tsx`, `src/pages/ProfilesSettingsPage.tsx`, `src/App.tsx`, `src/types/protocol.ts`, `src/i18n/{es,en}.json`: botones de **Instalar automáticamente / Instalar todos los componentes**, progreso en vivo, aviso de reinicio recomendado y estado de drivers en *Perfiles y Ajustes*.
- **Instalador NSIS y script autónomo:**
  - `scripts/install-deps.ps1`: comprueba e instala automáticamente WebView2, ViGEmBus e HidHide desde fuentes oficiales (elevación UAC solo si falta algo).
  - `instalar-dependencias.bat`: lanzador de doble clic en la raíz del proyecto.
  - `src-tauri/nsis/hooks.nsh` y `src-tauri/tauri.conf.json`: empaquetado de `scripts/install-deps.ps1` como recurso y hook `NSIS_HOOK_POSTINSTALL` no bloqueante para instalar ViGEmBus e HidHide durante la instalación de DriftZero.

### Verificación
- `scripts/install-deps.ps1` AST parse: `0` errores.
- `cargo test --manifest-path src-tauri/Cargo.toml`: **88 passed, 0 failed**, `0` warnings.
- `npx tsc --noEmit`: exit `0`.
- `npm run build` y `npm run tauri build`: exit `0` -> `src-tauri/target/release/bundle/nsis/DriftZero_1.0.0_x64-setup.exe` (`2.66 MiB`).

---

## Tutorial Interactivo de Primer Inicio (`OnboardingTour`)

### Qué se hizo
- `src-tauri/src/profiles/schema.rs` y `src/types/protocol.ts`: añadido `onboarding_completed: bool` (default `false`, retrocompatible con `settings.json` existentes) y cobertura en `app_settings_defaults_and_json_roundtrip`.
- `src/components/OnboardingTour.tsx`: tour guiado de 9 pasos con foco/spotlight por `data-tour`, navegación automática entre las 5 secciones, reposicionamiento inteligente del popover (scroll/resize), atajos de teclado (`←`, `→`/`Enter`, `Esc`), opción **Saltar tutorial** en todo momento y aviso de cómo volver a abrirlo desde *Perfiles y Ajustes*.
- `src/components/Sidebar.tsx`, `src/pages/{DashboardPage,CalibrationPage,SticksTriggersPage,BindsMacrosPage,ProfilesSettingsPage}.tsx` y `src/App.tsx`:
  - Añadidos anclajes `data-tour` en barra superior, visualizadores del dashboard, calibración, sticks/gatillos, binds/macros, perfiles, drivers y botón de tutorial.
  - Apertura automática únicamente en primer inicio (`!profilesLoading && !settings.onboarding_completed`).
  - Toast recordatorio (descartable, 7 s) al saltar el tutorial indicando dónde re-lanzarlo.
  - Nuevo botón **Volver a ver tutorial** dentro de *Perfiles y Ajustes → Preferencias de Aplicación*.
- `src/i18n/es.json` y `src/i18n/en.json`: textos completos ES/EN explicando de forma clara para qué sirve y cómo se usa cada sección.

### Verificación
- `cargo test --manifest-path src-tauri/Cargo.toml`: **88 passed, 0 failed**, `0` warnings.
- `npx tsc --noEmit`: exit `0`.
- `npm run build` y `npm run tauri build`: exit `0` -> `src-tauri/target/release/bundle/nsis/DriftZero_1.0.0_x64-setup.exe` (`2.67 MiB`).

---

## Calibración por Stick, Recorte del Tutorial y Modo Simple / Avanzado

### Qué se hizo
- **Calibración independiente por stick (`src/pages/CalibrationPage.tsx`):**
  - Estado separado por lado (`reports: Record<StickSide, CalibrationReport | null>` y `appliedSides: Record<StickSide, boolean>`).
  - Al cambiar al otro stick tras calibrar uno, se muestra como **Sin calibrar** en estado inicial (`idle`) listo para calibrar ambos controles.
  - Badges `Calibrado` / `Sin calibrar` bajo cada stick en vista previa y botón directo **Calibrar Stick Izquierdo / Derecho** en la pantalla de resultado.
- **Corrección de límites del tutorial (`src/components/OnboardingTour.tsx`):**
  - Foco/spotlight recortado al rectángulo visible de `<main>` y del viewport (`clampRectToVisibleContainer`).
  - Popover con `max-h-[calc(100vh-32px)] overflow-y-auto` y posicionamiento seguro que no se sale de los bordes de la ventana.
  - Dos recorridos según el modo: **Simple** (5 pasos) y **Avanzado** (9 pasos).
- **Modo Simple / Avanzado (`ui_mode`) y selector inicial:**
  - `src-tauri/src/profiles/schema.rs` y `src/types/protocol.ts`: añadido enum `UiMode` (`simple` | `advanced`, default `advanced`) persistido en `settings.json` con cobertura en tests.
  - `src/components/ModePickerModal.tsx`: selector de primer inicio con estética de la app para elegir **Modo Simple** o **Modo Avanzado** (con opción de iniciar o saltar el tutorial).
  - `src/components/Sidebar.tsx`, `src/pages/DashboardPage.tsx`, `src/pages/ProfilesSettingsPage.tsx` y `src/App.tsx`:
    - En **Modo Simple** solo se muestran inicio simplificado (visualizadores crudo vs corregido + acceso directo a calibración + estado de drivers), calibración guiada y ajustes básicos (sin perfiles, `.exe`, LED/vibración, ajuste fino ni binds/macros).
    - Selector **Modo de interfaz (Simple / Avanzado)** añadido en Ajustes para alternar en cualquier momento (con redirección segura a Inicio si se oculta la sección actual).
  - Textos ES/EN actualizados en `src/i18n/es.json` y `src/i18n/en.json`.

### Verificación
- `cargo test --manifest-path src-tauri/Cargo.toml`: **88 passed, 0 failed**, `0` warnings.
- `npx tsc --noEmit`: exit `0`.
- `npm run build` y `npm run tauri build`: exit `0` -> `src-tauri/target/release/bundle/nsis/DriftZero_1.0.0_x64-setup.exe` (`2.68 MiB`).

---

## Renombrado completo a Sticky

### Qué se hizo
- Renombradas todas las referencias de `DriftZero` / `driftzero` a `Sticky` / `sticky` en configuración, scripts, frontend y backend:
  - `src-tauri/tauri.conf.json` (`productName: "Sticky"`, `identifier: "com.sticky.controller"`, `title`, `publisher`, `startMenuFolder`).
  - `src-tauri/Cargo.toml` (`name = "sticky"`, `lib = "sticky_lib"`) y `src-tauri/src/main.rs`.
  - `package.json`, `index.html`, `.gitignore`, `instalar-dependencias.bat`, `scripts/install-deps.ps1`, `src-tauri/nsis/hooks.nsh`.
  - `src/i18n/{es,en}.json`, `src/App.tsx` (`StickyShell`, `sticky.lang`), `src/hooks/useProfiles.ts` (`sticky.theme`/`sticky.lang`), `src/types/protocol.ts`.
  - `src-tauri/src/{tray,commands,lib,engine}.rs`, `drivers/{hidhide,installer}.rs`, `output/{sendinput,vigem}.rs`, `profiles/{store,watcher}.rs` (rutas `%APPDATA%\Sticky\`, `sticky-data`, `sticky.exe`, hilos `sticky-*`, mensajes y tests).

### Verificación
- Búsqueda case-insensitive de `driftzero` / `drift zero` / `drift-zero` en código/config/scripts: `0` coincidencias.
- `cargo test --manifest-path src-tauri/Cargo.toml`: **88 passed, 0 failed**, `0` warnings.
- `npx tsc --noEmit`: exit `0`.
- `npm run build` y `npm run tauri build`: exit `0` -> `src-tauri/target/release/sticky.exe` y `src-tauri/target/release/bundle/nsis/Sticky_1.0.0_x64-setup.exe` (`2.68 MiB`).

# DriftZero — Plan y Especificación de Implementación

> ## ⚠️ LEER PRIMERO — Protocolo entre agentes
> 1. Antes de empezar cualquier fase, lee **`progreso.md`** (bitácora con notas, decisiones y avisos de las fases anteriores).
> 2. Al terminar tu fase, **añade tu sección al final de `progreso.md`** (qué hiciste, desviaciones de esta spec, problemas conocidos, avisos para el siguiente agente) y actualiza la tabla de estado.
> 3. Si cambias algo que contradice esta spec, anótalo en `progreso.md` (y corrige aquí si es un error de la spec).

> Documento maestro de arquitectura e implementación para **DriftZero**, una aplicación de escritorio para Windows 11 (x64) diseñada para diagnosticar, calibrar y corregir el *stick drift* de mandos **Sony DualSense** (USB y Bluetooth) en tiempo real, con emulación de mando virtual, remapeo de botones, macros, perfiles automáticos por juego y utilidades de hardware (LED, batería, vibración).

---

## 1. Resumen del Proyecto y Objetivos

**Nombre sugerido:** DriftZero  
**Plataforma objetivo:** Windows 11 (x64)  
**Mandos soportados en v1:**
- **DualSense estándar:** VID `0x054C`, PID `0x0CE6` (USB y Bluetooth)
- **DualSense Edge:** VID `0x054C`, PID `0x0DF2` (USB y Bluetooth)

**Salidas virtuales:**
- **Xbox 360 (XInput)** vía `ViGEmBus` (máxima compatibilidad en PC)
- **DualShock 4** vía `ViGEmBus` (útil para juegos con iconos PlayStation / touchpad)

**Principios de diseño obligatorios:**
1. **Latencia mínima:** procesamiento completo del loop HID → DSP → Salida virtual en `< 1 ms` (mando a 250–1000 Hz según conexión USB/BT).
2. **Cero asignaciones en el hot loop:** el hilo principal de lectura/procesamiento HID no debe reservar memoria dinámica (`Vec::push`, `String`, etc.), hacer I/O de disco, dormir (`sleep`) ni bloquearse en `Mutex` compartidos con la UI.
3. **UI moderna, oscura y sencilla:** interfaz limpia en React + Tailwind, con visualización en tiempo real fluida a 60 fps vía HTML5 `<canvas>` sin saturar el DOM.
4. **Seguridad estricta en HidHide:** la aplicación **nunca** debe dejar el mando físico oculto si se cierra normalmente, entra en pánico o pierde conexión. Debe incluir mecanismo automático de restauración y un botón de emergencia para desocultar todos los mandos.

---

## 2. Stack Tecnológico y Dependencias Exactas

### Prerrequisitos de Compilación (Windows 11)
- **Rust stable** (`rustup` con toolchain `x86_64-pc-windows-msvc`).
- **Visual Studio Build Tools** con la carga de trabajo **Desarrollo para el escritorio con C++** + **Windows 10/11 SDK** (requerido por `hidapi` y dependencias nativas de Windows).
- **Node.js 20+ LTS** y `npm` (o `pnpm`).
- **WebView2 Runtime** (preinstalado en Windows 11).

### Backend (`src-tauri/Cargo.toml`)
| Crate | Uso exacto | Notas / Features |
| --- | --- | --- |
| `tauri` | `"2"` | Features: `tray-icon` |
| `tauri-plugin-autostart` | `"2"` | Arranque automático con Windows |
| `tauri-plugin-opener` | `"2"` | Abrir enlaces oficiales de ViGEmBus / HidHide en el navegador |
| `tauri-plugin-dialog` | `"2"` | Selector de archivos `.exe` para vincular perfiles a juegos |
| `tauri-plugin-notification` | `"2"` | Notificación nativa de Windows al minimizar al System Tray en segundo plano |
| `tauri-plugin-single-instance` | `"2"` | Garantiza instancia única: si ya está en System Tray, enfoca la ventana existente en vez de duplicar proceso y mando virtual |
| `hidapi` | `"2"` | Lectura/escritura de reportes HID DualSense (USB/BT). Usar backend `windows-native` |
| `vigem-rust` | `"0.2"` | Emulación completa en Rust de Xbox 360 y DualShock 4 (`Ds4Report`), incluyendo suscripción a notificaciones de rumble/LED |
| `windows` | `"0.58"`+ | Features: `Win32_UI_Input_KeyboardAndMouse` (`SendInput`, `KEYEVENTF_SCANCODE`), `Win32_UI_WindowsAndMessaging` (`GetForegroundWindow`, `GetWindowThreadProcessId`), `Win32_System_Threading` (`OpenProcess`, `QueryFullProcessImageNameW`, `SetThreadPriority`, `THREAD_PRIORITY_HIGHEST`, `THREAD_PRIORITY_TIME_CRITICAL`), `Win32_System_Services` (detección servicios ViGEmBus/HidHide), `Win32_Foundation` |
| `arc-swap` | `"1"` | Intercambio lock-free del `Profile` activo y calibración sin bloquear el hilo HID |
| `crossbeam-channel` | `"0.5"` | Canales MPSC/SPSC rápidos y acotados entre UI/Watcher y el Engine |
| `serde` / `serde_json` | `"1"` | Serialización de perfiles, calibración, configuración e IPC |
| `crc32fast` | `"1"` | Cálculo de CRC-32 obligatorio para Output Reports Bluetooth (`0x31`) |
| `directories` | `"5"` | Ruta estándar `%APPDATA%\DriftZero\` para perfiles y configuración |
| `thiserror` | `"2"` | Manejo tipado de errores en drivers/HID/DSP |
| `tracing` / `tracing-subscriber` | `"0.1"` | Logs estructurados con archivo rotativo para diagnóstico |

### Frontend (`package.json`)
- **React 19** + **TypeScript 5**
- **Vite**
- **Tailwind CSS v4**
- **`lucide-react`** (iconos minimalistas)
- **`framer-motion`** (o `motion`) + transiciones CSS/Tailwind para animaciones fluidas de vista, modales, switches y micro-interacciones
- **HTML5 `<canvas>`** nativo (con `requestAnimationFrame` a 60 fps) para el visualizador de sticks (crudo vs. corregido), elipse de deadzone y gráfico interactivo de curvas de respuesta.
- **`@tauri-apps/api`** (`core`, `event`) y plugins JS equivalentes (`autostart`, `opener`, `dialog`, `notification`).

---

## 3. Arquitectura de Hilos, Flujo de Datos e IPC

### Diagrama de Arquitectura

```mermaid
flowchart LR
    DS["DualSense (USB / BT)"] -->|"HID Report 0x01 / 0x31"| ENG["Hilo Engine Rust<br/>(Prioridad Alta, 250-1000 Hz)"]
    ENG --> PARSE["Parser HID<br/>(Zero-Alloc)"]
    PARSE --> DSP["Pipeline DSP Anti-Drift<br/>(Offset + DZ + EMA + Curva + Hair-Trigger)"]
    DSP --> REMAP["Remapper + Merge Macros<br/>(Tick no bloqueante Instant)"]
    REMAP -->|"ViGEmBus"| VGP["Mando Virtual<br/>(Xbox 360 / DS4)"]
    VGP -.->|"Notificación Rumble Juegos"| ENG
    REMAP -->|"Win32 SendInput<br/>(Scan Codes)"| KBM["Teclado / Mouse"]
    ENG -->|"Output Report 0x02 / 0x31<br/>(LED + Vibración + CRC-32 BT, <=60 Hz)"| DS

    WATCH["Hilo Watcher<br/>(500 ms)"] -->|"GetForegroundWindow()<br/>+ Hotplug HID"| SWAP["ArcSwap<EngineConfig>"]
    UI["Frontend React + Canvas<br/>(Tauri WebView)"] -->|"Commands (guardar perfil,<br/>calibración, LED, drivers)"| SWAP
    SWAP -.->|"load() lock-free"| ENG

    ENG -->|"Snapshot atómico /<br/>try_send() drop-if-full"| TEL["Timer Telemetría<br/>(60 Hz solo si UI visible)"]
    TEL -->|"Tauri Channel / Event"| UI
```

### Reglas de Concurrencia y Rendimiento
1. **Hilo Engine (`src-tauri/src/engine.rs`):**
   - Prioridad elevada con `SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST)`.
   - Usa `hidapi::HidDevice::read_timeout(&mut buf, 4)` para poder responder a comandos de apagado/cambio de salida sin quedar colgado si no llegan paquetes.
   - Lee `ArcSwap<RuntimeConfig>` con `.load()` al inicio de cada iteración (operación lock-free de pocos nanosegundos). `RuntimeConfig` contiene un `CompiledProfile` (`Copy` / sin `HashMap` ni `String`, con tabla fija `[CompiledBind; InputButton::COUNT]` e índices `usize` de macros) compilado fuera del hot loop al cargar o editar un `Profile`.
   - **Rate-limit obligatorio de Output Reports:** nunca escribir reportes de salida (`0x02`/`0x31`) a 250–1000 Hz en cada iteración del loop. Enviarlos únicamente cuando cambie el estado de LED o vibración y con un tope máximo de `50–60 Hz` para evitar saturar la cola Bluetooth de Windows y provocar picos de latencia.
   - **Modo Demo / Simulador de Drift en Rust:** cuando esté activo sin mando físico (o en modo prueba), el Engine genera muestras crudas sintéticas a 250 Hz y las pasa por el mismo `dsp::stick::process_stick` real para garantizar fidelidad 1:1 con la UI.
   - **Prohibido** en este hilo: `std::thread::sleep()`, locks de `std::sync::Mutex` que también tome la UI, escrituras a disco, llamadas `HidHideCLI.exe`, o `emit()` directo a Tauri por cada paquete HID.
2. **Hilo Watcher:**
   - Corre cada `500 ms`.
   - Consulta la ventana en primer plano (`GetForegroundWindow` → PID → `QueryFullProcessImageNameW` → nombre de `.exe`).
   - Si el `.exe` coincide con `linked_exes` de algún perfil y `auto_switch` está activo, intercambia el perfil en `ArcSwap` y encola actualización de LED al Engine.
   - Monitorea reconexión/hotplug si el Engine reporta estado desconectado.
3. **Telemetría hacia la UI (60 Hz):**
   - El Engine actualiza un struct `TelemetryFrame` (crudo LX/LY/RX/RY/L2/R2, corregido LX/LY/RX/RY/L2/R2, máscara de botones, batería, Hz medidos, estado USB/BT, error activo) en un buffer protegido por `Arc<Mutex<...>>` con `try_lock()` o triple buffer/atómicos.
   - Un hilo/task independiente despierta cada `16.6 ms` (~60 Hz) **solo si la ventana principal está visible** (pausa cuando está minimizada a System Tray) y envía el snapshot a React vía **Tauri `Channel`** (preferible a `emit` global para telemetría continua).
4. **Calibración:**
   - Cuando el wizard de calibración está activo, el Engine empuja muestras crudas `(lx, ly, rx, ry)` a un canal acotado (`crossbeam_channel::bounded(1024)`) usando `try_send()`. El procesador de calibración corre fuera del loop crítico.
5. **Rumble Passthrough (Juego → ViGEmBus → DualSense):**
   - Un listener ligero recibe las notificaciones de vibración del mando virtual (`vigem-rust` notifications para `large_motor` y `small_motor`), actualiza un estado atómico de vibración deseada y el Engine la reenvía al DualSense físico (respetando el rate-limit de `<= 60 Hz`), ya que HidHide oculta el mando físico ante los juegos.

---

## 4. Estructura de Carpetas del Repositorio

```text
Drift/
├── implementacion.md
├── package.json
├── tsconfig.json
├── vite.config.ts
├── index.html
├── src/
│   ├── main.tsx
│   ├── App.tsx
│   ├── index.css
│   ├── i18n/
│   │   ├── index.ts             # Hook/contexto ligero de traducción ES/EN
│   │   ├── es.json              # Diccionario Español (default)
│   │   └── en.json              # Diccionario Inglés
│   ├── types/
│   │   └── protocol.ts          # Tipos TS espejo de structs Rust (Profile, Telemetry, Calibration, Drivers)
│   ├── hooks/
│   │   ├── useTelemetry.ts      # Suscripción 60 Hz al Tauri Channel
│   │   ├── useProfiles.ts       # CRUD de perfiles y estado activo
│   │   └── useDrivers.ts        # Estado ViGEmBus / HidHide
│   ├── canvas/
│   │   ├── StickVisualizer.tsx  # <canvas> 60fps: crudo vs corregido + elipse deadzone + estela
│   │   ├── CurveEditor.tsx      # <canvas> interactivo para curva de respuesta y anti-deadzone
│   │   └── DriftTestArena.tsx   # Simulador visual 2D Antes vs. Después (mira/cámara que deriva vs fija)
│   ├── components/
│   │   ├── Sidebar.tsx
│   │   ├── DriverBanner.tsx     # Alerta/asistente si falta ViGEmBus o HidHide
│   │   ├── TriggerBar.tsx       # Barra en vivo de L2/R2 + umbrales Hair-Trigger
│   │   ├── ButtonPicker.tsx     # Selector visual de botones DualSense / teclas
│   │   └── DualSenseDiagram.tsx # Esquema SVG interactivo del DualSense (sticks, botones y L2/R2 en vivo)
│   └── pages/
│       ├── DashboardPage.tsx
│       ├── CalibrationPage.tsx
│       ├── SticksTriggersPage.tsx
│       ├── BindsMacrosPage.tsx
│       └── ProfilesSettingsPage.tsx
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/
    │   └── default.json
    ├── icons/
    └── src/
        ├── main.rs              # Bootstrap Tauri, panic hook para desocultar HidHide, autostart
        ├── lib.rs               # Registro de commands, state y setup
        ├── tray.rs              # System Tray (Mostrar, Activar/Pausar, Perfil, Desocultar, Salir)
        ├── engine.rs            # Loop principal HID -> DSP -> Remap/Macros -> Salida virtual
        ├── commands.rs          # Tauri commands expuestos al frontend
        ├── hid/
        │   ├── mod.rs
        │   ├── dualsense.rs     # Descubrimiento USB/BT, Feature Report 0x05, parser 0x01/0x31
        │   └── output.rs        # Output Reports USB (0x02) y BT (0x31) con CRC-32
        ├── dsp/
        │   ├── mod.rs
        │   ├── stick.rs         # Normalización, offset, re-escalado asimétrico, deadzone, EMA, curva
        │   └── trigger.rs       # Hair-trigger y modo digital L2/R2
        ├── output/
        │   ├── mod.rs
        │   ├── vigem.rs         # Wrapper ViGEmBus (X360 y DS4 virtual)
        │   └── sendinput.rs     # Inyección teclado/mouse Win32 con scan codes
        ├── macros/
        │   ├── mod.rs
        │   └── runner.rs        # Motor de macros no bloqueante (secuencias, turbo, toggle)
        ├── calibration/
        │   ├── mod.rs
        │   └── analyzer.rs      # Reposo, histéresis, circularidad, recomendación DZ y salud
        ├── drivers/
        │   ├── mod.rs
        │   ├── detector.rs      # Detección de servicios ViGEmBus e HidHide
        │   └── hidhide.rs       # Whitelist, ocultar/desocultar, cleanup seguro y emergencia
        └── profiles/
            ├── mod.rs
            ├── schema.rs        # Structs Profile, StickConfig, TriggerConfig, Bind, Macro, AppSettings
            ├── store.rs         # Persistencia JSON en %APPDATA%\DriftZero\
            └── watcher.rs       # Detección de ventana/proceso activo cada 500 ms
```

---

## 5. Protocolo HID de DualSense (USB y Bluetooth)

### Detección de Conexión (USB vs. Bluetooth)
- Al enumerar dispositivos con `hidapi`:
  - `vendor_id == 0x054C` y `product_id` en `[0x0CE6, 0x0DF2]`.
  - En Windows HID (`windows-native`), filtrar primariamente con `device_info.usage_page() == 0x0001 && device_info.usage() == 0x0005` (HID Gamepad).
  - Complementar la detección de transporte con `device_info.interface_number() == 3` (USB) o `interface_number() == -1` + GUID/descriptor Bluetooth en `path` (`bth`/`{00001124-0000-1000-8000-00805f9b34fb}`).
  - **Confirmación definitiva:** por el primer byte (`report_id`) recibido y longitud del paquete: USB = `0x01` (64 bytes), BT extendido = `0x31` (78 bytes).
  - **Prioridad USB sobre Bluetooth:** si el usuario conecta el cable USB mientras el mando estaba emparejado por Bluetooth (mismo `serial_number`/MAC), priorizar la conexión USB para evitar leer dos interfaces simultáneas del mismo mando.

### Activación del Reporte Extendido en Bluetooth (Crítico)
Al conectarse por Bluetooth, el DualSense inicialmente envía un **reporte corto `0x01`** (10 bytes) que **no incluye** batería, giroscopio ni reportes extendidos ni permite escribir LED/vibración.

**Acción obligatoria al abrir el mando por Bluetooth:**
- Leer el **Feature Report `0x05`** (datos de calibración IMU, buffer de 41 bytes con `buf[0] = 0x05`).
- Esto le indica al firmware del DualSense que cambie automáticamente a **Input Report extendido `0x31` (78 bytes)** y habilite la escritura de **Output Reports `0x31`**.
- Reintentar una vez si el primer `read()` sigue entregando `0x01` de 10 bytes.

### Mapa de Bytes Exacto — Input Reports

| Campo | Offset USB (`0x01`, 64 B) | Offset BT (`0x31`, 78 B) | Tipo / Bits |
| --- | :---: | :---: | --- |
| Report ID | `0` (`0x01`) | `0` (`0x31`) | `u8` |
| BT Tag / Seq | — | `1` | `u8` |
| **Stick Izquierdo X (LX)** | `1` | `2` | `u8` (`0` izq, `128` centro, `255` der) |
| **Stick Izquierdo Y (LY)** | `2` | `3` | `u8` (`0` arriba, `128` centro, `255` abajo) |
| **Stick Derecho X (RX)** | `3` | `4` | `u8` (`0` izq, `128` centro, `255` der) |
| **Stick Derecho Y (RY)** | `4` | `5` | `u8` (`0` arriba, `128` centro, `255` abajo) |
| **Gatillo L2 (Analógico)** | `5` | `6` | `u8` (`0..=255`) |
| **Gatillo R2 (Analógico)** | `6` | `7` | `u8` (`0..=255`) |
| Contador de secuencia | `7` | `8` | `u8` |
| **D-Pad + Botones frontales** | `8` | `9` | Bits `0..=3`: D-Pad hat (`0`=N, `1`=NE, `2`=E, `3`=SE, `4`=S, `5`=SW, `6`=W, `7`=NW, `8`=reposo). Bit `4`: Square, Bit `5`: Cross, Bit `6`: Circle, Bit `7`: Triangle |
| **Shoulders + Menu + L3/R3** | `9` | `10` | Bit `0`: L1, Bit `1`: R1, Bit `2`: L2 digital, Bit `3`: R2 digital, Bit `4`: Create, Bit `5`: Options, Bit `6`: L3, Bit `7`: R3 |
| **PS + Touchpad + Mute + Edge** | `10` | `11` | Bit `0`: PS, Bit `1`: Touchpad click, Bit `2`: Mute. Exclusivos **DualSense Edge (`0x0DF2`)**: Bit `4`: FnLeft, Bit `5`: FnRight, Bit `6`: PaddleLeft (trasero izq), Bit `7`: PaddleRight (trasero der) |
| **Batería y estado de carga** | `53` | `54` | Nibble bajo (`b & 0x0F`): nivel `0..=10` (aprox. `min(n * 10 + 5, 100)`%). Nibble alto (`b >> 4`): `0`=descargando, `1`=cargando, `2`=cargado. Valores `> 2` (ej. `0x0A..=0x0F`) indican error/anomalía térmica o de voltaje de carga y deben manejarse sin pánico |

> **Nota:** En Bluetooth, todos los offsets de payload se desplazan exactamente **`+1` byte** respecto a USB. Definir un helper `parse_common(payload: &[u8])` donde para USB se pasa `&buf[1..]` y para BT se pasa `&buf[2..]` evita duplicar lógica y errores de índice.

### Output Reports (LED RGB y Vibración)

#### 1. USB — Report ID `0x02` (48 bytes)
| Offset | Valor / Descripción |
| :---: | --- |
| `0` | `0x02` (Report ID) |
| `1` | `valid_flag0`: `0x03` (bit `0` = rumble compatible, bit `1` = motor derecho/izquierdo) |
| `2` | `valid_flag1`: `0x04` (bit `2` = LED RGB) \| `0x10` (opcional Player LEDs) |
| `3` | Motor vibración **derecho** (alta frecuencia / débil, `0..=255`) |
| `4` | Motor vibración **izquierdo** (baja frecuencia / fuerte, `0..=255`) |
| `39` | `valid_flag2`: `0x02` (`DS_OUTPUT_VALID_FLAG2_LIGHTBAR_SETUP_CONTROL_ENABLE`) |
| `42` | `lightbar_setup`: `0x02` (`DS_LIGHTBAR_SETUP_LIGHT_OUT`, habilita control directo del LED RGB en firmwares recientes) |
| `44` | **Player LEDs** (bitmask 5 LEDs, ej. `0x04` = LED central) |
| `45` | **Lightbar R** (`0..=255`) |
| `46` | **Lightbar G** (`0..=255`) |
| `47` | **Lightbar B** (`0..=255`) |

#### 2. Bluetooth — Report ID `0x31` (78 bytes) — Desplazamiento `+2` + `DS_OUTPUT_TAG` + CRC-32 obligatorio
> **Crítico:** A diferencia del Input Report BT (que desplaza `+1` byte), el Output Report BT (`dualsense_output_report_bt`) incluye **2 bytes de cabecera adicionales** (`seq_tag` y `tag`) antes del bloque común, por lo que **todos los campos comunes se desplazan `+2` bytes** respecto a USB. Definir un helper `fill_output_common(common: &mut [u8; 47], ...)` pasando `&mut buf[1..48]` en USB y `&mut buf[3..50]` en BT para evitar cualquier error de índice.

| Offset | Valor / Descripción |
| :---: | --- |
| `0` | `0x31` (Report ID) |
| `1` | `(output_seq << 4)` (`seq_tag`: contador rotativo `0..15` en el nibble alto, incrementado en cada envío) |
| `2` | `0x10` (**`DS_OUTPUT_TAG`, obligatorio**) |
| `3` | `0x03` (`valid_flag0`, igual que USB `[1]`) |
| `4` | `0x04` (`valid_flag1`, igual que USB `[2]`, `\| 0x10` para Player LEDs) |
| `5` | Motor vibración derecho (`0..=255`) |
| `6` | Motor vibración izquierdo (`0..=255`) |
| `41` | `0x02` (`valid_flag2`, igual que USB `[39]`) |
| `44` | `0x02` (`lightbar_setup`, igual que USB `[42]`) |
| `46` | Player LEDs (igual que USB `[44]`) |
| `47` | Lightbar R (igual que USB `[45]`) |
| `48` | Lightbar G (igual que USB `[46]`) |
| `49` | Lightbar B (igual que USB `[47]`) |
| `74..=77` | **CRC-32 (little-endian)** |

**Cálculo exacto del CRC-32 en Bluetooth (OBLIGATORIO):**
```rust
let mut hasher = crc32fast::Hasher::new();
hasher.update(&[0xA2]); // Header BT HID output report (NO se incluye en buf)
hasher.update(&buf[0..74]); // Desde report_id (0x31) hasta byte 73 inclusive
let crc = hasher.finalize();
buf[74..78].copy_from_slice(&crc.to_le_bytes());
```
Sin este prefijo `0xA2` y el checksum en los últimos 4 bytes little-endian, **el DualSense descarta silenciosamente** cualquier comando de LED o vibración por Bluetooth.

---

## 6. Motor Matemático Anti-Drift (Pipeline DSP Exacto)

El pipeline `process_stick(raw_x: u8, raw_y: u8, cfg: &StickConfig, state: &mut StickFilterState, dt: f32) -> (f32, f32)` se ejecuta por separado para el stick izquierdo y el derecho.

### Paso 1: Normalización `u8 -> f32` (`[-1.0, 1.0]`)
```text
nx = (raw_x as f32 - 127.5) / 127.5
ny = (raw_y as f32 - 127.5) / 127.5
```
*(Convención interna: `+X` derecha, `+Y` abajo igual que HID; al exportar a ViGEmBus X360 invertir `Y` porque XInput usa `+Y` arriba.)*

### Paso 2: Compensación de Offset + Re-escalado Asimétrico
Usando el centro calibrado `(cx, cy)` y los límites calibrados `(min_x, max_x, min_y, max_y)` (en coordenadas normalizadas `[-1.0, 1.0]`, defaults `cx=0, cy=0, min=-1, max=1`):
```text
sx = if nx >= cx {
    (nx - cx) / max(max_x - cx, 0.2)
} else {
    (nx - cx) / max(cx - min_x, 0.2)
}
sy = if ny >= cy {
    (ny - cy) / max(max_y - cy, 0.2)
} else {
    (ny - cy) / max(cy - min_y, 0.2)
}
sx = clamp(sx, -1.0, 1.0)
sy = clamp(sy, -1.0, 1.0)
```
Esto garantiza que incluso si el centro está corrido a `x = +0.12`, seguirás alcanzando `-1.0` y `+1.0` completos en ambos lados sin perder velocidad de giro.

### Paso 3: Deadzone Interior (Radial o Elíptica/Asimétrica) + Deadzone Exterior
Sea `outer = clamp(cfg.outer_deadzone, 0.5, 1.0)` (default `1.0`).

- **Modo Radial** (`dz = cfg.deadzone_x`):
  ```text
  r = sqrt(sx*sx + sy*sy)
  if r <= dz {
      state.prev_x = 0.0
      state.prev_y = 0.0
      return (0.0, 0.0)
  }
  norm_r = clamp((r - dz) / max(outer - dz, 0.001), 0.0, 1.0)
  scale = norm_r / r
  ox = sx * scale
  oy = sy * scale
  ```
- **Modo Elíptico / Asimétrico** (`dz_x = cfg.deadzone_x`, `dz_y = cfg.deadzone_y`):
  Ideal cuando un stick tiene drift fuerte en un eje (ej. vertical `0.14`) y casi nulo en el otro (ej. horizontal `0.03`).
  ```text
  ux = sx / max(dz_x, 0.0001)
  uy = sy / max(dz_y, 0.0001)
  e = sqrt(ux*ux + uy*uy)
  if e <= 1.0 {
      state.prev_x = 0.0
      state.prev_y = 0.0
      return (0.0, 0.0)
  }
  // Distancia radial en dirección actual hasta la elipse de deadzone y hasta el borde exterior
  r = sqrt(sx*sx + sy*sy)
  dir_x = sx / r
  dir_y = sy / r
  dz_at_angle = 1.0 / sqrt((dir_x / max(dz_x, 0.0001))^2 + (dir_y / max(dz_y, 0.0001))^2)
  norm_r = clamp((r - dz_at_angle) / max(outer - dz_at_angle, 0.001), 0.0, 1.0)
  ox = dir_x * norm_r
  oy = dir_y * norm_r
  ```
*(Nota: el re-escalado continuo evita el "salto" brusco al salir de la deadzone. Resetear `state.prev_x` y `state.prev_y` a `0.0` al entrar en la deadzone evita que el filtro anti-jitter arrastre un vector residual antiguo al volver a mover el stick en otra dirección.)*

### Paso 4: Filtro Anti-Jitter / Anti-Picos Condicional Invariante a la Frecuencia (Opcional)
Para suavizar ruido del potenciómetro **sin introducir input lag** en flicks rápidos y con comportamiento consistente entre USB (250 Hz) y Bluetooth (250–800 Hz variables):
```text
if cfg.jitter_filter_enabled {
    dt_clamped = clamp(dt, 0.0005, 0.05)
    step_scale = dt_clamped / 0.004 // Base de referencia: 250 Hz (4 ms)
    delta = hypot(ox - state.prev_x, oy - state.prev_y)
    // Solo suavizar cuando la velocidad normalizada es pequeña (zona de micro-temblor)
    if (delta / step_scale) < cfg.jitter_threshold && hypot(ox, oy) < 0.35 {
        base_alpha = clamp(cfg.jitter_alpha, 0.05, 1.0) // ej. 0.25 a 250 Hz
        alpha = 1.0 - (1.0 - base_alpha).powf(step_scale)
        ox = state.prev_x + alpha * (ox - state.prev_x)
        oy = state.prev_y + alpha * (oy - state.prev_y)
    }
    state.prev_x = ox
    state.prev_y = oy
}
```
Además, añadir un **snap-to-zero** si `hypot(ox, oy) < 0.002` tras el suavizado para evitar valores fantasma de `±1` en la salida.

### Paso 5: Curva de Respuesta y Anti-Deadzone (FPS)
Sea `r = clamp(hypot(ox, oy), 0.0, 1.0)`. Si `r == 0.0`, devolver `(0.0, 0.0)`.
1. **Curva de respuesta** (`gamma` o presets):
   - Lineal: `gamma = 1.0`
   - Precisión (suave al centro): `gamma = 1.6`–`2.2`
   - Agresiva (rápida al centro): `gamma = 0.6`–`0.8`
   ```text
   curved = r.powf(cfg.response_gamma)
   ```
2. **Anti-Deadzone** (`anti_dz` en `0.0..=0.45`, default `0.0`):
   Compensa juegos que imponen su propia zona muerta grande:
   ```text
   final_r = if cfg.anti_deadzone > 0.0 {
       cfg.anti_deadzone + curved * (1.0 - cfg.anti_deadzone)
   } else {
       curved
   }
   factor = final_r / r
   return (ox * factor, oy * factor)
   ```

### Paso 6: Hair-Trigger en Gatillos L2 / R2
Sea `t = raw_trigger as f32 / 255.0`.
- `min_t = cfg.min_threshold` (ej. `0.05`), `max_t = cfg.max_threshold` (ej. `0.40` para Hair-Trigger corto).
- Si `cfg.hair_trigger_digital`:
  ```text
  out = if t >= min_t { 1.0 } else { 0.0 }
  ```
- Si analógico:
  ```text
  out = clamp((t - min_t) / max(max_t - min_t, 0.05), 0.0, 1.0)
  ```
- Convertir a `u8`: `(out * 255.0).round() as u8` y actualizar el bit digital L2/R2 cuando `out > 0.0`.

---

## 7. Asistente de Calibración Guiada y Diagnóstico Automático

El wizard (`CalibrationPage.tsx` + `src-tauri/src/calibration/analyzer.rs`) analiza **un stick a la vez** (Izquierdo o Derecho, o ambos en secuencia) en 3 pasos guiados:

### Paso 1 — Reposo (3 segundos)
- Instrucción: *"Deja el mando apoyado sobre la mesa sin tocar los sticks."*
- Recolecta muestras crudas normalizadas `(x_i, y_i)`.
- Calcula:
  - Centro promedio: `cx = mean(x)`, `cy = mean(y)`
  - Desviación estándar: `std_x`, `std_y`
  - Ruido pico desde el centro: `noise_x = max(|x_i - cx|)`, `noise_y = max(|y_i - cy|)`

### Paso 2 — Histéresis / Snap-back (4 direcciones)
- Instrucción paso a paso: *"Lleva el stick al máximo hacia [ARRIBA / ABAJO / IZQUIERDA / DERECHA], mantenlo 0.5 s, suéltalo de golpe y espera 1 s."*
- Para cada dirección, espera a que el stick vuelva cerca del centro (`|x - cx| < 0.35 && |y - cy| < 0.35`) y se estabilice (últimos 400 ms del segundo de espera).
- Registra el centro residual medio de esa dirección `(rx_d, ry_d)`.
- Calcula la histéresis máxima por eje:
  ```text
  hyst_x = max_{d in 4 dirs} (|rx_d - cx|)
  hyst_y = max_{d in 4 dirs} (|ry_d - cy|)
  ```

### Paso 3 — Circularidad y Rango (5 segundos)
- Instrucción: *"Gira el stick en círculos completos tocando el borde exterior durante 5 segundos."*
- Captura límites extremos: `min_x, max_x, min_y, max_y`.
- Divide el ángulo `[0°, 360°)` en **36 sectores de 10°**, guarda el radio máximo `r_max[k]` por sector (solo sectores visitados con `r > 0.7`) y calcula el **Error de Circularidad (%)**:
  ```text
  circularity_error_pct = avg_error_from_1.0 * 100.0
  // donde error[k] = |r_max[k] - 1.0|  (ideal: < 7% excelente, 7-12% normal, > 12% alto)
  ```

### Recomendación Automática y Clasificación de Salud
```text
recommended_dz_x = clamp(max(noise_x, hyst_x) * 1.25 + 0.015, 0.02, 0.45)
recommended_dz_y = clamp(max(noise_y, hyst_y) * 1.25 + 0.015, 0.02, 0.45)
```
También calcular el modo sugerido: si `|recommended_dz_x - recommended_dz_y| > 0.03`, recomendar **Deadzone Elíptica**; si no, **Radial**.

**Clasificación de salud del stick** (usando `worst = max(max(|cx|, |cy|), max(noise_x, noise_y), max(hyst_x, hyst_y))`):
- `worst < 0.05` → **Saludable** (verde)
- `0.05 <= worst < 0.12` → **Drift Leve** (cyan/amarillo — compensación casi imperceptible)
- `0.12 <= worst < 0.25` → **Drift Moderado** (naranja — offset + deadzone elíptica recomendados)
- `worst >= 0.25` → **Drift Severo** (rojo — el software mitiga, pero se sugiere limpieza o cambio a Hall Effect / TMR)

Al finalizar, el usuario ve el resumen antes/después y pulsa **"Aplicar al perfil actual"** (o guardar como calibración base global del mando).

---

## 8. Sistema de Remapeo, Macros y Perfiles Automáticos

### Esquema JSON / Rust de `Profile`
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OutputMode {
    Xbox360,
    DualShock4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DeadzoneMode {
    Radial,
    Elliptical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerConfig {
    pub min_threshold: f32,
    pub max_threshold: f32,
    pub hair_trigger_digital: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InputButton {
    Cross, Circle, Square, Triangle,
    L1, R1, L2Click, R2Click, L3, R3,
    DpadUp, DpadDown, DpadLeft, DpadRight,
    Create, Options, Ps, TouchpadClick, Mute,
    FnLeft, FnRight, PaddleLeft, PaddleRight, // DualSense Edge (0x0DF2)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BindTarget {
    GamepadButton(InputButton),
    Key { scan_code: u16, extended: bool },
    MouseButton { button: MouseBtn },
    Macro { macro_id: String },
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MacroMode {
    Sequence,              // Ejecuta pasos una vez al presionar
    Turbo { hz: u8 },      // Rapid-fire (5..=30 Hz) mientras se mantiene
    Toggle,                // Un toque mantiene activo, otro toque suelta
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroStep {
    pub action: MacroAction, // PressButton / ReleaseButton / PressKey / ReleaseKey / Delay
    pub delay_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroDef {
    pub id: String,
    pub name: String,
    pub mode: MacroMode,
    pub target: Option<BindTarget>, // Usado por Turbo / Toggle
    pub steps: Vec<MacroStep>,      // Usado por Sequence
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub remaps: std::collections::HashMap<InputButton, BindTarget>,
    pub macros: Vec<MacroDef>,
    pub linked_exes: Vec<String>,   // ej. ["r5apex.exe", "cs2.exe"] (case-insensitive)
    pub led_rgb: [u8; 3],
    pub led_battery_indicator: bool,
}
```

### `CompiledProfile` para el Hot Loop (Zero-Alloc Real)
- `Profile` usa `HashMap<InputButton, BindTarget>` y `String` (`macro_id`) porque es cómodo para JSON e IPC con la UI.
- **Al publicar el perfil activo en `ArcSwap`**, compilarlo fuera del hot loop a un `CompiledProfile` (`Copy` en la tabla de binds): reemplaza el `HashMap` por un array fijo `[CompiledBind; InputButton::COUNT]` e índices numéricos `macro_index: usize` (acceso `O(1)`, cero asignaciones y cero `String` en el hilo Engine).

### Coherencia Analógica/Digital en `L2Click` y `R2Click`
- En salida `Xbox360` (`XInput`), `LT` y `RT` son ejes analógicos (`0..=255`), no botones digitales independientes.
- Si `L2Click` (o `R2Click`) está remapeado a otro botón, tecla, macro o `Disabled`, el Engine debe **forzar el eje analógico virtual correspondiente (`LT`/`RT`) a `0`** para evitar doble disparo en el juego.
- Si cualquier otro botón se remapea hacia `GamepadButton(L2Click / R2Click)`, el Engine debe escribir **`255`** en el eje `LT`/`RT` virtual correspondiente.

### Motor de Macros No Bloqueante (`src-tauri/src/macros/runner.rs`)
- **Regla crítica:** nunca usar `thread::sleep` para delays de macros.
- Cada ejecución activa se almacena en un `ActiveMacro` con `next_step_at: Instant`, `step_index: usize` y estado de botones/teclas actualmente retenidos por esa macro.
- En cada iteración del loop Engine:
  - `runner.tick(Instant::now(), &raw_buttons, &mut out_buttons, &mut kbm_events)`
  - Para **Turbo (`5..=30 Hz`)**: alterna press/release usando `half_period = Duration::from_secs_f32(1.0 / (2.0 * hz as f32))`.
  - Para **Toggle**: detecta flanco de subida (`pressed && !prev_pressed`) y cambia un booleano de estado retenido.
  - Para **Sequence**: avanza pasos mientras `now >= active.next_step_at`.
- **Seguridad al cancelar:** al cambiar de perfil, pausar la app o desconectar el mando, el `runner.reset()` **emite automáticamente `Release` de todas las teclas/botones que haya dejado presionados**, evitando teclas "pegadas" en Windows.

### Inyección de Teclado y Mouse (`src-tauri/src/output/sendinput.rs`)
- Usar **`SendInput`** con **`KEYEVENTF_SCANCODE`** (y `KEYEVENTF_EXTENDEDKEY` cuando corresponda, ej. flechas, `Home`, `End`, `RAlt`, `RCtrl`).
- **NO** enviar únicamente virtual-key codes (`wVk`) sin scan code, porque muchos juegos DirectInput/RawInput los ignoran.
- Incluir una tabla limpia de mapeo `tecla -> (scan_code, extended)` compatible con layout físico.
- **Aislamiento UIPI de Windows:** `driftzero.exe` debe ejecutarse como `asInvoker` (sin exigir elevación permanente, para que `tauri-plugin-autostart` funcione al iniciar sesión en Windows). Si un juego corre elevado como Administrador, `ViGEmBus` sigue funcionando normalmente (driver kernel), pero Windows bloquea `SendInput` hacia esa ventana; mostrar aviso informativo en la pestaña *Binds y Macros*.

### Detección Automática de Perfiles por Juego
- El hilo Watcher consulta cada `500 ms`:
  1. `GetForegroundWindow()`
  2. `GetWindowThreadProcessId()`
  3. `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)`
  4. `QueryFullProcessImageNameW()` → extrae solo el basename en minúsculas (ej. `r5apex.exe`).
- Si coincide con `linked_exes` de algún perfil, lo activa.
- Si **no** coincide con ninguno (y no es la propia ventana `driftzero.exe`), vuelve al perfil marcado con `is_default: true`.
- Incluir opción global `auto_switch_enabled: bool` para permitir fijar un perfil manualmente.

---

## 9. Asistente de Drivers (ViGEmBus e HidHide) y Seguridad

### Detección Automática al Iniciar (`src-tauri/src/drivers/detector.rs`)
Comprobar mediante Win32 Service Control Manager o rutas estándar + existencia de servicio:
- **ViGEmBus:**
  - Verificar servicio `ViGEmBus` (o intentar instanciar `vigem_rust::Client::connect()`).
  - Enlace oficial: `https://github.com/nefarius/ViGEmBus/releases`
- **HidHide:**
  - Verificar servicio `HidHide` y existencia de `C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe` (o abrir `\\.\HidHide`).
  - Enlace oficial: `https://github.com/nefarius/HidHide/releases`

### Flujo de Onboarding en UI (`DriverBanner.tsx`)
- Si falta ViGEmBus → mostrar aviso bloqueante para la salida virtual (con botón para abrir descarga oficial + botón **"Volver a comprobar"**). La lectura HID, visualización y calibración siguen funcionando incluso sin ViGEmBus.
- Si falta HidHide → mostrar aviso recomendado explicando el riesgo de **doble entrada** en juegos, con enlace de descarga y botón de re-comprobación.

### Gestión Segura de HidHide (`src-tauri/src/drivers/hidhide.rs`)
- **Conversión obligatoria de ruta:** `hidapi` devuelve un *Device Interface Path* (`\\?\hid#vid_054c&pid_0ce6...#{guid}`), **que `HidHideCLI.exe --dev-hide` rechaza**. Se debe resolver el **PnP Device Instance Path** (`HID\VID_054C&PID_0CE6&MI_03\...`) ejecutando `HidHideCLI.exe --dev-gaming` (parseando su JSON `deviceInstancePath`) o mediante `CfgMgr32` (`CM_Get_Device_IDW`). Tener en cuenta que un mismo DualSense tiene **un Instance Path para USB y otro distinto para Bluetooth**.
- **Alcance de ocultamiento:** HidHide solo intercepta nuevas llamadas `CreateFile`. Activar el ocultamiento al iniciar la corrección (antes de lanzar el juego) y avisar en UI que, si un juego o `joy.cpl` ya tenía abierto el mando antes de activar HidHide, puede ser necesario reiniciar el juego o reconectar el mando.
- Operaciones soportadas (vía `HidHideCLI.exe` ocultando ventana con `CREATE_NO_WINDOW`, o IOCTLs directos si se desea evitar subprocess):
  1. **Whitelist:** registrar el path absoluto del propio `driftzero.exe` (`--app-reg "<path>"`).
  2. **Ocultar:** registrar la `deviceInstancePath` del DualSense físico (`--dev-hide "<deviceInstancePath>"`) y activar ocultamiento (`--cloak-on`).
  3. **Desocultar:** desactivar ocultamiento y quitar la `deviceInstancePath` (`--dev-unhide`, `--cloak-off`).
  4. **Emergencia:** comando/botón **"Desocultar todos los mandos"** que desactiva `--cloak-off` y limpia las reglas registradas por DriftZero.
- **Manejo de permisos/UAC:** mantener el manifiesto del binario principal como `asInvoker` (para no romper `autostart`). Si `HidHideCLI.exe` devuelve acceso denegado, elevar puntualmente la invocación de `HidHideCLI.exe` (o mostrar un botón claro para **reiniciar como Administrador** cuando sea necesario) en vez de fallar en silencio.
- **Prevención estricta de mando oculto al salir:**
  - Registrar limpieza en `RunEvent::ExitRequested` / `RunEvent::Exit` de Tauri.
  - Implementar `Drop` en el guard de HidHide.
  - Registrar un `std::panic::set_hook` que ejecute el desocultamiento antes de abortar.
  - Al iniciar, revisar si quedó una sesión previa sucia (flag `hidhide_active.lock` en `%APPDATA%\DriftZero\`) y ofrecer/restaurar automáticamente.

---

## 10. Diseño de Interfaz (UI/UX)

- **Estética y Temas (Claro / Oscuro):** interfaz limpia y moderna con **alternancia entre Modo Oscuro y Modo Claro** (botón de cambio rápido en la barra superior/lateral, persistido en `settings.json` y respetando la preferencia del sistema en el primer arranque). En **Tailwind CSS v4**, declarar `@custom-variant dark (&:where(.dark, .dark *));` en `src/index.css` para que el toggle manual mediante la clase `.dark` en `<html>` funcione sin quedar atado únicamente a `prefers-color-scheme`.
  - *Modo Oscuro (default):* fondo `zinc-950`, tarjetas `zinc-900`, bordes `zinc-800`, texto `zinc-100`, acento `cyan-400` (señal corregida) y `rose-400`/`amber-400` (señal cruda/drift).
  - *Modo Claro:* fondo `slate-50`, tarjetas `white`, bordes `slate-200`, texto `slate-900`, acento `cyan-600` (señal corregida) y `rose-500`/`amber-500` (señal cruda/drift).
  - Los visualizadores `<canvas>` (`StickVisualizer` y `CurveEditor`) leen dinámicamente las variables CSS / tema activo para adaptar fondo, grilla, etiquetas y colores de vector sin parpadeos.
- **Animaciones fluidas y Hovers:**
  - Transiciones suaves al cambiar entre las 5 secciones (`fade` + `translateY` sutil de 150–220 ms con `framer-motion` / `AnimatePresence`).
  - Tarjetas y botones con hovers pulidos (elevación sutil, transición de color/borde luminoso con acento suave, micro-escala `active:scale-[0.98]`, foco accesible).
  - Sidebar con indicador activo animado (`layoutId` deslizante), toggles animados estilo spring y transiciones de estado en el wizard de calibración.
  - Respetar `prefers-reduced-motion` del sistema operativo desactivando animaciones no esenciales si el usuario lo prefiere.
- **Layout:** barra lateral fija izquierda (5 secciones) + barra superior compacta con estado del mando (USB/BT, batería %, polling rate en Hz, perfil activo), botón de cambio **Claro / Oscuro** y switch maestro **Activar Corrección**.
- **Idioma (i18n):** soporte ligero **Español / Inglés** mediante diccionarios JSON en `src/i18n/` (`es.json`, `en.json`), **Español por defecto** y selector en *Perfiles y Ajustes* (sincronizado con el idioma elegido durante la instalación cuando aplique).

| Sección | Componentes y Funcionalidades |
| --- | --- |
| **1. Dashboard En Vivo** | Doble `<canvas>` grande lado a lado: **Señal Cruda** (con puntos/estela del drift real) vs. **Señal Corregida** (con elipse/círculo de deadzone). **Esquema visual interactivo del DualSense** (`DualSenseDiagram.tsx`) que refleja en vivo sticks (alternando o superponiendo señal cruda vs. corregida), botones presionados y barras de L2/R2. **Zona de Prueba del Drift — Antes vs. Después** (`DriftTestArena.tsx`): campo 2D tipo mira/cámara con botón *Mantener para ver SIN corrección* donde el indicador **Sin corrección (rojo)** deriva solo por el drift real y el indicador **Con DriftZero (cyan)** permanece inmóvil en el centro hasta mover el stick intencionalmente, con contador de deriva evitada y botón *Resetear posición*. Incluye además un **Modo Demo / Simulador de Drift** opcional (para probar la corrección con drift sintético si no hay mando conectado). Contadores de coordenadas en vivo `(X, Y)`, estado de ViGEmBus/HidHide, batería, Hz y switch maestro. |
| **2. Calibración Guiada** | Wizard de 3 pasos (Reposo → Histéresis 4 direcciones → Circularidad 360°), indicador visual de progreso y dirección, resultado con gráfico de circularidad, etiqueta de salud del stick, valores recomendados y botón **"Aplicar al perfil"**. |
| **3. Sticks y Gatillos** | Selector Stick Izquierdo / Derecho, selector de modo **Radial / Elíptica**, sliders numéricos finos (offset, deadzone X/Y, deadzone exterior, anti-jitter, anti-deadzone), `CurveEditor.tsx` interactivo con presets (Lineal / Precisión FPS / Agresivo) y barras live de L2/R2 con controles de Hair-Trigger. |
| **4. Binds y Macros** | Lista visual de botones DualSense para remapear a otro botón de mando, tecla (capturando scan code en vivo), clic de mouse, macro o deshabilitado. Editor de macros con modos **Secuencia** (lista de pasos + delay ms), **Turbo** (slider 5–30 Hz) y **Toggle**. |
| **5. Perfiles y Ajustes** | CRUD de perfiles (crear, duplicar, eliminar, marcar por defecto), selector de `.exe` vinculados + switch de cambio automático por juego, selector de **color LED RGB** + modo batería + botón **Test de vibración**, estado de drivers + botón **Desocultar todos los mandos**, toggle **Iniciar con Windows** y minimizar a **System Tray**. |

---

## 11. Plan de Implementación por Fases

### Fase 0 — Scaffolding y Setup de Entorno
- **Acciones:**
  - Inicializar proyecto Tauri v2 + React + TypeScript + Vite + Tailwind CSS v4 en `c:\Users\Mateo\Desktop\Drift`.
  - Configurar `src-tauri/Cargo.toml` con todas las dependencias de la Sección 2 (incluyendo `vigem-rust` y `tauri-plugin-single-instance`).
  - Configurar `tauri.conf.json` (título `DriftZero`, tamaño inicial `1180x760`, mínimo `980x640`) y permisos explícitos ACL en `src-tauri/capabilities/default.json` (`core:default`, `autostart`, `dialog`, `opener`, `notification`).
  - Añadir `@custom-variant dark (&:where(.dark, .dark *));` en `src/index.css`.
  - Crear la estructura de carpetas vacía/stub de backend y frontend (incluyendo `src/i18n/index.ts`, `es.json`, `en.json`).
- **Verificación obligatoria:**
  - `cargo check --manifest-path src-tauri/Cargo.toml` sin errores.
  - `npm run build` sin errores.

### Fase 1 — HID DualSense + Parser USB/BT + Output LED/Vibración
- **Archivos:** `src-tauri/src/hid/dualsense.rs`, `src-tauri/src/hid/output.rs`, `src-tauri/src/hid/mod.rs`.
- **Acciones:**
  - Descubrimiento de DualSense (`0x0CE6`, `0x0DF2`) filtrando por `usage_page == 0x0001 && usage == 0x0005`, distinguiendo USB/Bluetooth y priorizando USB si ambos están activos.
  - Lectura del Feature Report `0x05` al conectar por BT para activar reporte extendido `0x31`.
  - Parser zero-alloc con helper común para `0x01` (USB) y `0x31` (BT), incluyendo los 4 botones exclusivos de DualSense Edge (`FnLeft`, `FnRight`, `PaddleLeft`, `PaddleRight`) y manejo seguro de estados de batería `> 2`.
  - Envío de LED RGB y vibración con helper común `fill_output_common`: USB (`0x02`, `lightbar_setup = 0x02` en `[42]`) y BT (`0x31`, `seq_tag` en `[1]`, **`DS_OUTPUT_TAG = 0x10` en `[2]`**, bloque común en `+2` bytes, y CRC-32 `0xA2` en `[74..78]`).
  - Tests unitarios con buffers de ejemplo USB y BT (incluyendo verificación de botones Edge, offsets exactos de salida BT y CRC-32 calculado).
- **Verificación obligatoria:**
  - `cargo test --manifest-path src-tauri/Cargo.toml hid::` pasando en verde.
  - Prueba manual con DualSense conectado (USB y/o BT): confirmar lectura de sticks/botones/batería y que cambia el color LED y vibra.

### Fase 2 — Schema de Perfiles, Motor DSP Anti-Drift y Analizador de Calibración
- **Archivos:** `src-tauri/src/profiles/schema.rs`, `src-tauri/src/profiles/mod.rs`, `src-tauri/src/dsp/stick.rs`, `src-tauri/src/dsp/trigger.rs`, `src-tauri/src/calibration/analyzer.rs`.
- **Acciones:**
  - Definir los structs base en `profiles/schema.rs` (incluyendo `InputButton` con botones DualSense Edge y la base de `CompiledProfile` para el hot loop) para que Fase 3 los reutilice sin duplicar tipos.
  - Implementar los 6 pasos exactos del pipeline DSP de la Sección 6 (incluyendo reset de `state.prev_x`/`prev_y` al entrar en deadzone y EMA invariante a la frecuencia usando `dt`).
  - Implementar los 3 pasos de análisis de calibración (reposo, histéresis, circularidad 36 sectores, fórmula `recommended_dz`, salud) de la Sección 7.
  - Tests unitarios exhaustivos: offset estático (+10/-5), re-escalado asimétrico alcanzando `±1.0`, continuidad en el borde de deadzone radial y elíptica, reset de estado EMA en deadzone, equivalencia del filtro entre 250 Hz y 500 Hz, anti-deadzone, Hair-Trigger digital/analógico y diagnóstico de calibración.
- **Verificación obligatoria:**
  - `cargo test --manifest-path src-tauri/Cargo.toml dsp:: calibration::` pasando en verde.

### Fase 3 — Drivers (ViGEmBus/HidHide), Engine Loop y Telemetría 60 Hz
- **Archivos:** `src-tauri/src/drivers/detector.rs`, `src-tauri/src/drivers/hidhide.rs`, `src-tauri/src/output/vigem.rs`, `src-tauri/src/engine.rs`, `src-tauri/src/commands.rs`.
- **Acciones:**
  - Detección de ViGEmBus e HidHide.
  - Gestión segura de HidHide resolviendo el **PnP `deviceInstancePath`** vía `HidHideCLI.exe --dev-gaming` (o `CfgMgr32`), whitelist, ocultar/desocultar, aviso de procesos ya abiertos, panic hook y emergencia.
  - Wrapper **`vigem-rust`** soportando cambio dinámico entre Xbox 360 (`X360`) y DualShock 4 (`Ds4Report`), más **Rumble Passthrough** desde las notificaciones de ViGEm hacia el DualSense físico.
  - Hilo Engine de prioridad alta con `ArcSwap<CompiledProfile>`, rate-limit de Output Reports (`<= 60 Hz` / solo cambios), cálculo de Hz reales, canal de telemetría a 60 Hz y **Modo Demo / Simulador de Drift** ejecutando el DSP real en Rust.
  - Exponer commands Tauri iniciales para controlar el engine, LED, vibración, simulador y drivers.
- **Verificación obligatoria:**
  - `cargo check --manifest-path src-tauri/Cargo.toml` sin errores.
  - Prueba manual en `gamepad-tester.com` o `joy.cpl`: confirmar que el mando virtual responde limpio (X360 y DS4), recibe vibración en juegos, con el físico oculto por HidHide (sin doble entrada), y que al cerrar la app el DualSense físico vuelve a estar visible.

### Fase 4 — Remapeo, Macros, Perfiles JSON y Watcher de `.exe`
- **Archivos:** `src-tauri/src/output/sendinput.rs`, `src-tauri/src/macros/runner.rs`, `src-tauri/src/profiles/store.rs`, `src-tauri/src/profiles/watcher.rs` (ampliando `schema.rs` si requiere campos adicionales).
- **Acciones:**
  - Compilación `Profile` → `CompiledProfile` con tabla fija `O(1)` (`[CompiledBind; InputButton::COUNT]`) e índices `usize` de macros para cero asignaciones en el hot loop.
  - Coherencia analógica/digital en `L2Click`/`R2Click` para salida `Xbox360` (anular `LT`/`RT` si se remapea el click; enviar `255` si otro botón apunta a `L2Click`/`R2Click`).
  - Inyección de teclado/mouse vía `SendInput` con `KEYEVENTF_SCANCODE` (documentando limitación UIPI ante juegos elevados).
  - Motor de macros no bloqueante (`Sequence`, `Turbo`, `Toggle`) con `reset()` seguro de teclas/botones.
  - Persistencia JSON en `%APPDATA%\DriftZero\profiles.json` y `settings.json` con perfiles por defecto.
  - Hilo Watcher cada `500 ms` con cambio automático por `.exe`.
  - Tests unitarios del motor de macros (turbo timing, toggle edge detection, liberación en reset) y compilación de remapeos `CompiledProfile`.
- **Verificación obligatoria:**
  - `cargo test --manifest-path src-tauri/Cargo.toml macros:: profiles::` pasando en verde.
  - Prueba manual de un remapeo a tecla en Notepad y cambio automático al alternar ventanas.

### Fase 5 — Frontend React + Tailwind + Visualizadores `<canvas>`
- **Archivos:** `src/types/protocol.ts`, `src/hooks/*`, `src/canvas/*`, `src/components/*`, `src/pages/*`, `src/App.tsx`.
- **Acciones:**
  - Implementar las 5 vistas de la Sección 10 con diseño limpio, responsive y soporte completo de **Modo Claro / Oscuro** persistido en `settings.json` (incluyendo adaptación dinámica de paleta en los `<canvas>`).
  - Implementar animaciones fluidas y hovers pulidos (transiciones de sección, indicador activo deslizante en sidebar, tarjetas/botones con hover suave y feedback táctil, toggles animados, respetando `prefers-reduced-motion`).
  - `StickVisualizer.tsx`: `<canvas>` con `devicePixelRatio` nítido, grilla polar, estela corta opcional, elipse/círculo de deadzone superpuesto y vector crudo vs. corregido a 60 fps usando refs (sin `setState` por frame).
  - `CurveEditor.tsx`: gráfico interactivo de curva `gamma` + `anti_deadzone`.
  - `DualSenseDiagram.tsx`: esquema SVG interactivo del DualSense mostrando sticks (toggle/superposición crudo vs. corregido), botones activos y barras de L2/R2 en tiempo real.
  - `DriftTestArena.tsx`: arena visual 2D Antes vs. Después tipo mira/cámara donde el indicador rojo deriva con el drift real y el cyan permanece inmóvil con DriftZero activo, con botón *Mantener para ver SIN corrección*, contador de deriva evitada, botón *Resetear posición* y modo Demo/Simulador de drift sintético.
  - `DriverBanner.tsx` integrado con enlaces oficiales y botón de re-comprobación.
- **Verificación obligatoria:**
  - `npm run build` y `npx tsc --noEmit` sin errores ni warnings de tipos.
  - Prueba visual y de uso en `npm run tauri dev` comprobando bajo uso de CPU, fluidez del canvas, suavidad de animaciones/hovers y contraste correcto en ambos modos (Claro y Oscuro).

### Fase 6 — System Tray, Autostart, Instalador NSIS y Pulido Final
- **Archivos:** `src-tauri/src/tray.rs`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json`.
- **Acciones:**
  - Icono en System Tray con menú: *Abrir DriftZero*, *Activar/Pausar corrección*, *Cambiar perfil*, *Desocultar mandos*, *Salir*.
  - Al cerrar la ventana principal (`CloseRequested`), interceptar el cierre para **mantener la app en segundo plano en el System Tray** (ocultando la ventana con `api.prevent_close()` y pausando la telemetría de 60 Hz) y mostrar una **notificación nativa de Windows** vía `tauri-plugin-notification` avisando: *"DriftZero sigue ejecutándose en segundo plano en la bandeja del sistema. Haz clic en el icono para abrirlo o salir."* (incluir en Ajustes opciones para mostrar el aviso siempre / solo la primera vez / nunca, y para cambiar si la X minimiza al Tray o cierra la app).
  - Al pulsar *Salir* desde Tray, detener Engine y restaurar HidHide antes de terminar.
  - Inicializar `tauri-plugin-single-instance` como **primer plugin** en `lib.rs` para restaurar y enfocar la ventana existente desde el System Tray al abrir nuevamente el acceso directo.
  - Integrar `tauri-plugin-autostart`.
  - Configurar empaquetado **Tauri v2 NSIS** en `src-tauri/tauri.conf.json` (ver Sección 13): `targets: ["nsis"]`, `displayLanguageSelector: true`, `languages: ["Spanish", "English"]`, `installMode: "both"` (permite elegir ruta de instalación y alcance por usuario/sistema), creación de acceso directo en **Escritorio** y **Menú Inicio**, y metadatos Win32 completos (`publisher`, `shortDescription`, icono).
  - Compilar binario de release e instalador único.
- **Verificación obligatoria:**
  - `cargo test --manifest-path src-tauri/Cargo.toml` (suite completa).
  - `npm run tauri build` generando el instalador único `src-tauri/target/release/bundle/nsis/DriftZero_*_x64-setup.exe` sin errores.
  - Instalar ese `.exe` en prueba manual y confirmar: selector de idioma (ES/EN), selector de ruta de instalación, creación del acceso directo en el Escritorio, entrada en *Aplicaciones instaladas* de Windows con desinstalador funcional, arranque minimizado, pausa de telemetría cuando la ventana está oculta y cierre limpio restaurando HidHide.

---

## 12. Errores Comunes (Pitfalls) a Evitar

1. **Olvidar `DS_OUTPUT_TAG`, el desplazamiento `+2` o el CRC-32 en Bluetooth (`0x31`):** en el Output Report BT, los bytes comunes empiezan en `[3]` (con `seq_tag` en `[1]` y `DS_OUTPUT_TAG = 0x10` en `[2]`), y sin el prefijo `0xA2` en el hash CRC-32 little-endian en `[74..78]`, el DualSense ignora completamente los comandos de LED y vibración por BT.
2. **No leer el Feature Report `0x05` por Bluetooth:** el mando se queda en el reporte corto `0x01` de 10 bytes sin batería ni soporte de salida extendida.
3. **Usar `SendInput` sin scan codes (`KEYEVENTF_SCANCODE`):** muchos juegos ignoran eventos de teclado sintetizados solo con virtual-key code (`wVk`).
4. **Bloquear el hilo HID con macros o I/O:** usar `sleep()` o guardar JSON en disco dentro del loop de 1000 Hz introduce picos de latencia y jitter en el aim.
5. **Dejar el mando oculto en HidHide:** un crash o cierre abrupto sin `Drop` / `panic::set_hook` / botón de emergencia hace que el usuario crea que su mando se rompió.
6. **Re-renderizar React a 1000 Hz:** siempre hacer downsample a 60 Hz en el backend y pintar los sticks en `<canvas>` leyendo desde un `useRef` o callback directo, sin disparar `setState` en todo el árbol React.
7. **Invertir mal el eje Y de ViGEmBus:** en HID de DualSense `Y=0` es **arriba** y `Y=255` es **abajo**; en Xbox 360 (XInput) `i16::MAX` es **arriba** y `i16::MIN` es **abajo**. (En DS4 virtual `Y=0` vuelve a ser arriba.)
8. **Ocultar la app en el filtro de `HidHide` en lugar de añadirla a whitelist:** si `driftzero.exe` no está en la whitelist de HidHide con su path exacto, ni siquiera la propia app podrá leer el DualSense.
9. **Pasar el path crudo de `hidapi` a `HidHideCLI --dev-hide`:** `HidHide` exige el PnP *Device Instance Path* (`HID\VID_054C&PID_0CE6...`), no el *Device Interface Path* (`\\?\hid#...`) que entrega `hidapi`; obtenerlo con `HidHideCLI.exe --dev-gaming` o `CfgMgr32`.
10. **Saturar Bluetooth enviando Output Reports en cada tick del loop:** limitar escrituras de LED/vibración a cambios de estado y máx. 50–60 Hz, y suscribirse al callback de rumble de `vigem-rust` para reenviarlo al DualSense físico y no perder vibración en juegos.

---

## 13. Empaquetado, Instalador NSIS y Consideraciones de Antivirus / SmartScreen

### Instalador único de Windows (Tauri v2 NSIS)
Al ejecutar `npm run tauri build`, Tauri v2 genera un único instalador ejecutable `src-tauri/target/release/bundle/nsis/DriftZero_<version>_x64-setup.exe` listo para compartir (sin enviar carpetas sueltas). Este instalador permite:
- Elegir **idioma** (Español / Inglés) al iniciar.
- Elegir **ruta de instalación** y si se instala solo para el usuario actual o para todos los usuarios (`installMode: "both"`).
- Crear automáticamente el **acceso directo en el Escritorio** y en el Menú Inicio.
- Registrarse en *Configuración → Aplicaciones instaladas* de Windows con **desinstalador limpio**.
- Incluir **WebView2 Bootstrapper** por defecto si el PC destino no lo tuviera (en Windows 11 ya viene preinstalado).

#### Configuración recomendada en `src-tauri/tauri.conf.json`
```json
{
  "productName": "DriftZero",
  "version": "1.0.0",
  "identifier": "com.driftzero.app",
  "bundle": {
    "active": true,
    "targets": ["nsis"],
    "publisher": "DriftZero",
    "shortDescription": "Calibración y corrección de stick drift para DualSense en Windows",
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/128x128@2x.png",
      "icons/icon.ico"
    ],
    "windows": {
      "webviewInstallMode": {
        "type": "downloadBootstrapper"
      },
      "nsis": {
        "displayLanguageSelector": true,
        "languages": ["Spanish", "English"],
        "installMode": "both",
        "startMenuFolder": "DriftZero",
        "installerIcon": "icons/icon.ico",
        "compression": "lzma"
      }
    }
  }
}
```
> **Nota:** Por defecto el template NSIS de Tauri v2 muestra la opción/creación de acceso directo en el Escritorio y Menú Inicio, selector de ruta y pantalla de finalización. Verificar tras el build que el instalador efectivamente cree el acceso directo en el escritorio del usuario.

### Buenas prácticas para evitar falsos positivos de Antivirus
Las apps de bajo nivel que leen HID, usan `SendInput` e interactúan con drivers (`ViGEmBus`/`HidHide`) pueden disparar heurísticas genéricas si parecen "sospechosas". Para minimizarlo al máximo:
1. **No usar compresores ni ofuscadores** (prohibido `UPX` o packers externos sobre el `.exe` de Rust o el instalador).
2. **Completar todos los metadatos Win32** (`productName`, `publisher`, `version`, `shortDescription`, icono `.ico` propio) en `tauri.conf.json`.
3. **Escanear antes de compartir:** subir el `.exe` generado a [VirusTotal](https://www.virustotal.com/) para verificar cuántos motores lo marcan.
4. **Enviar falsos positivos a Microsoft (gratis):** si Microsoft Defender llegara a marcarlo erróneamente, subir el binario como falso positivo en el portal **Microsoft Security Intelligence (WDSI)** para que lo revisen y lo pongan en lista blanca.
5. **Preferir GitHub Releases sobre MediaFire:** aunque MediaFire sirve para pruebas rápidas, los navegadores y Windows suelen tener mejor reputación y menos bloqueos con descargas servidas desde **GitHub Releases** (especialmente si el proyecto es público/open source), además de permitir publicar el hash SHA-256.

### Aviso de Windows SmartScreen (sin firma digital)
> **Importante:** No confundir un **bloqueo de antivirus** con el aviso azul **"Windows protegió su PC — Editor desconocido"** de SmartScreen.
> - Si el instalador **no está firmado digitalmente** (*code signing*), Windows 11 mostrará esa pantalla al descargar el `.exe` desde internet (MediaFire, GitHub, Discord, etc.). El usuario puede abrirlo pulsando *"Más información → Ejecutar de todas formas"*.
> - Para **eliminar por completo** ese aviso en cualquier PC nuevo se necesita firmar el `.exe` y el instalador con un certificado de firma de código de pago (por ejemplo **Azure Trusted Signing** o un certificado **OV/EV** de una CA reconocida).


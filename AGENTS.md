# RustyTasks — Guía y Contexto del Proyecto

## 1. Objetivo del proyecto
**RustyTasks** es un monitor de sistema y administrador de tareas nativo para Windows (con base multiplataforma) escrito en **Rust + GPUI**. Está diseñado para funcionar como aplicación de escritorio independiente (`apps/rustytasks`) y, al mismo tiempo, como crates desacoplados y embebibles (`crates/monitor-core` y `crates/monitor-ui`) para integrarse directamente dentro de [`gelenmedya/rustyfiles`](https://github.com/gelenmedya/rustyfiles) (por ejemplo, como pestaña/ventana integrada y menú contextual de archivos bloqueados).

## 2. Reglas estrictas *clean-room* y licencia MIT
- **Licencia del repositorio**: 100 % **MIT** ([LICENSE](LICENSE)).
- **Prohibición absoluta de contaminación AGPL**:
  - **NO** leer, copiar, traducir ni adaptar código, structs, shaders, íconos, traducciones ni recursos desde `Argus-main` (que tiene licencia `AGPL-3.0-or-later`).
  - Toda funcionalidad inspirada en referencias externas debe implementarse desde cero (*clean-room*) a partir de documentación oficial de Microsoft (Win32, IP Helper, Restart Manager) y APIs de crates permisivos.
- **Política de dependencias (`deny.toml`)**:
  - Solo se permiten licencias permisivas: `MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `CDLA-Permissive-2.0`.
  - Cualquier dependencia copyleft (`AGPL`, `GPL`, `LGPL`) debe ser rechazada. Verificar con `cargo deny check licenses`.

## 3. Stack técnico y compatibilidad con `rustyfiles`
- **Rust**: `edition = "2024"`, toolchain MSVC (`stable-x86_64-pc-windows-msvc`), Windows SDK `10.0.26100.0`.
- **UI**: `gpui-kit = "0.9.0"` (alineado con `gelenmedya/rustyfiles`; resuelve `gpui-component 0.9.1`, `gpui-pre 0.3.12`, `gpui-kit-assets 0.9.1`).
- **Telemetría y sistema**:
  - `sysinfo = "0.37"` (`MIT`)
  - `windows = "0.62"` (`MIT / Apache-2.0`) con features `Win32_Foundation`, `Win32_System_Threading`, `Win32_System_RestartManager`, `Win32_NetworkManagement_IpHelper`, `Win32_Networking_WinSock` (solo en `monitor-core` bajo Windows).
  - `serde` (`derive`), `anyhow`.
- **Perfil dev**: `[profile.dev.package."*"] opt-level = 2` en el `Cargo.toml` raíz para mantener fluida la renderización GPU en modo desarrollo.

## 4. Arquitectura del workspace
- **`crates/monitor-core`** (sin dependencia de GPUI):
  - `src/lib.rs`: modelos de dominio (`SystemSnapshot`, `ProcessEntry`, `HistoryBuffer` de 60 muestras incluyendo `disk_io_bytes_per_sec`, `CpuCoreUsage`, `MemoryStats`, `DiskStats`, `NetworkStats`, `ConnectionEntry`, `FileLocker`), filtrado y ordenamiento (`filter_and_sort_processes`).
  - `src/collector.rs`: `SystemMonitor` para muestreo en vivo de CPU total y por núcleo, RAM/swap, discos, tasas de red, procesos y tasa de disco I/O.
  - `src/actions.rs`: finalizar procesos y cambiar prioridad (`OpenProcess`, `TerminateProcess`, `SetPriorityClass` en Windows).
  - `src/connections.rs`: tabla de sockets TCP/UDP IPv4 con PID y nombre de proceso (`GetExtendedTcpTable` / `GetExtendedUdpTable`).
  - `src/file_locks.rs`: detección de procesos que bloquean un archivo mediante **Windows Restart Manager API** (`RmStartSession`, `RmRegisterResources`, `RmGetList`, `RmEndSession`).
  - `src/format.rs`: formateo legible de bytes, porcentajes, tasas y tiempo de actividad.
- **`crates/monitor-ui`**:
  - `src/lib.rs`: `MonitorView`, `MonitorConfig`, `MonitorTab` (`Processes`, `Performance`, `Connections`, `FileLocks`), `PerfSection` (`Cpu`, `Memory`, `Disks`, `Network`), barra de título integrada y bucle asíncrono de muestreo.
  - `src/palette.rs`: `UiPalette` para modos Claro/Oscuro inspirada en Fluent / WinUI 3, `heat_pill_bg` y `process_avatar_hue`.
  - `src/charts.rs`: `smooth_area_chart` (curvas Bézier cúbicas por GPU con `canvas` + `PathBuilder`, degradado vertical `linear_gradient` y punto indicador final) y `normalize_rates`.
  - `src/sidebar.rs`: riel de navegación lateral con íconos SVG, indicador de pestaña activa, badges tabulares y resumen de equipo/uptime.
  - `src/processes_view.rs`: tira superior con 4 tarjetas de telemetría en vivo (`CPU`, `Memoria`, `Disco I/O`, `Red`), filtro "Solo activos", tabla virtualizada (`uniform_list`) con monogramas de color y píldoras térmicas, y barra de acciones contextual al seleccionar un proceso.
  - `src/performance_view.rs`: layout maestro-detalle con riel de dispositivos a la izquierda, gráfico principal de 60 s con grilla y tarjetas/cuadrículas específicas por sección.
  - `src/connections_view.rs` y `src/file_locks_view.rs`: vistas estilizadas con badges de protocolo/estado y consulta directa de bloqueos de archivo.
- **`apps/rustytasks`**:
  - `src/main.rs`: punto de entrada que registra `gpui_kit::assets::AllAssets`, abre la ventana con `TitleBar::window_options()`, sincroniza apariencia del sistema y soporta el flag `--file-lock <ruta>`.

## 5. Estándares visuales (Windows 11 / WinUI 3 Fluent)
- **Ventana sin bordes**: usar `TitleBar::window_options()` y `TitleBar::new()` integrado con píldora de telemetría en vivo, pausa y selector Claro/Oscuro.
- **Iconografía**: usar los SVG de Lucide embebidos vía `gpui_kit::assets::AllAssets` y `gpui_kit::component::Icon::new(IconName::...)`.
- **Gráficos vectoriales**: usar `smooth_area_chart` con curvas Bézier cúbicas y relleno en degradado vertical; evitar gráficos de barras toscos.
- **Limpieza visual**: superficie por capas (`UiPalette`), filas aireadas con separadores sutiles en lugar de zebra agresivo, avatares/monogramas determinísticos por proceso y tinte térmico discreto en valores altos.

## 6. Comandos de verificación y ejecución
```powershell
# Ejecutar pruebas unitarias (7 pruebas en monitor-core)
cargo test --workspace

# Compilar binario de escritorio
cargo build -p rustytasks

# Ejecutar la aplicación
cargo run -p rustytasks

# Abrir directamente en Archivos en uso con ruta precargada
cargo run -p rustytasks -- --file-lock "C:\ruta\al\archivo.ext"
```
- **Nota operativa en Windows al lanzar desde terminal/agente**: usar `Start-Process -Wait` en segundo plano/daemon para que Windows no cierre la ventana de `rustytasks.exe` al finalizar el comando padre.

## 7. Estado actual y próximos pasos posibles
- **Estado actual**: workspace *clean-room* MIT completo, rediseño visual WinUI 3 implementado, `cargo test --workspace` pasando (7/7 pruebas en `monitor-core`), `cargo build -p rustytasks` compilando limpio y ventana verificada en ejecución.
- **Evolución sugerida**:
  - Ajustes finos de interfaz tras probar el rediseño visual.
  - Vista en árbol / agrupación de procesos por aplicación.
  - Lecturas de GPU / SMART / temperaturas usando únicamente APIs nativas o crates permisivos.
  - Pestaña de Servicios / Inicio o historial persistente.
  - Integración directa de `monitor-core` y `monitor-ui` dentro de `rustyfiles`.

# TaskPulse — Suite Pulse

Monitor de sistema y administrador de tareas nativo para Windows x64 escrito desde cero en **Rust + GPUI**, bajo licencia **MIT** (*clean-room*, 0% telemetría, compatible con [`gelenmedya/rustyfiles`](https://github.com/gelenmedya/rustyfiles)).

- **Landing page:** [patoma89.github.io/taskpulse](https://patoma89.github.io/taskpulse/)
- **Patoma89 App Center:** [patoma89.github.io](https://patoma89.github.io/)
- **Repositorio:** [github.com/Patoma89/taskpulse](https://github.com/Patoma89/taskpulse)

## Características principales (10 pestañas)

- **Procesos:** Tira superior con 5 gráficos en vivo a 60 FPS (CPU, Memoria, Disco, Red en MB/s o Mbps, GPU), agrupación por aplicación expandible, resaltado térmico por umbrales configurables, menú contextual con clic derecho (`Finalizar proceso`, `Finalizar árbol`, `Suspender` / `Reanudar` hilos, `Modo de eficiencia` EcoQoS, `Prioridad`, `Destacados`, `Copiar`, `Abrir ubicación`) e inspector lateral detallado con metadatos Win32 (`FileDescription`, empresa, usuario, integridad, arquitectura, hilos, identificadores, proceso padre clicable).
- **Rendimiento:** Gráficos suaves por categoría (`CPU`, `Memoria`, `Disco`, `Red`, `GPU` vía DXGI + NVML) con vistas **Resumen | Detalles**: CPUID/microcódigo/C-States, ranuras SMBIOS, salud **NVMe SMART**, adaptadores IPv4/IPv6 y soporte opcional *clean-room* para **PawnIO** (temperaturas DTS por núcleo, potencia RAPL, placa base y tiempos DRAM MCHBAR).
- **Servicios:** Listado Win32 Service Control Manager (SCM) con menú contextual (`Iniciar`, `Detener`, `Reiniciar`, cambio real de `Tipo de inicio` incl. inicio retrasado, `Ir al proceso`, `Copiar`, `Anclar arriba`, notas persistentes y eliminación segura).
- **Inicio:** Gestión de entradas en registro `Run`, `StartupApproved` y carpetas de inicio.
- **Conexiones:** Tabla TCP/UDP IPv4 en vivo vía IP Helper API (`GetExtendedTcpTable` / `GetExtendedUdpTable`).
- **Historial:** Gráfico continuo a 60 FPS multi-métrica con eje derecho superpuesto, minimapa de `1 min` / `5 min` / `15 min` y tabla de procesos recientes (`Momento` / `Intervalo`) con minigráficos de tendencia.
- **Componentes:** Configuración dedicada para **bandeja del sistema** (tarjeta hover en tiempo real y panel rápido con clic derecho), monitor de escritorio, barra de tareas y umbrales térmicos/de carga en vivo.
- **Archivos en uso:** Detección de procesos que bloquean cualquier archivo vía **Windows Restart Manager API** (`--file-lock <ruta>`).
- **Configuración:** 10 categorías WinUI 3 Fluent con scroll continuo, buscador, tema Claro/Oscuro, Mica Alt/Acrylic/Opaco, color de acento, elevación UAC, PawnIO opcional, sustitución opcional de `taskmgr.exe`, reglas automáticas por programa e importación/exportación JSON.
- **Acerca de:** Diagnóstico rápido copiables, licencia MIT, dependencias permisivas y enlaces de comunidad (`App Center`, `GitHub`, `Discord`, `YouTube`, `Twitch`).

## Arquitectura del workspace

- `crates/monitor-core`: Telemetría Win32, procesos, detalles PE/Token, acciones, SCM, inicio, sockets IP Helper, DXGI y Restart Manager. Sin dependencia de GPUI.
- `crates/monitor-ui`: Interfaz Fluent GPUI reutilizable sobre `gpui-kit = "0.9.0"`.
- `apps/rustytasks`: Binario de escritorio (`TaskPulse`).

## Compilar y ejecutar

```powershell
# Ejecutar pruebas unitarias
cargo test --workspace

# Ejecutar TaskPulse en desarrollo
cargo run -p rustytasks

# Compilar binario release portable
cargo build --release -p rustytasks

# Abrir directamente en Archivos en uso con una ruta precargada
cargo run -p rustytasks -- --file-lock "C:\ruta\al\archivo.ext"
```

## Cómo integrarlo dentro de RustyFiles

1. Referencia `crates/monitor-core` y `crates/monitor-ui` dentro del workspace de `rustyfiles` (ambos usan `gpui-kit = "0.9.0"` y licencia `MIT`).
2. Agrega las dependencias:
   ```toml
   monitor-core = { path = "../crates/monitor-core" }
   monitor-ui = { path = "../crates/monitor-ui" }
   ```
3. Abre una ventana con `MonitorView::new(window, cx)` o directamente para archivos bloqueados con `MonitorView::new_for_file_lock(path, window, cx)`.

## Licencia y política clean-room

100% **MIT** ([LICENSE](LICENSE)). Incluye `deny.toml` para verificar con `cargo deny check licenses` que todas las dependencias utilicen únicamente licencias permisivas.

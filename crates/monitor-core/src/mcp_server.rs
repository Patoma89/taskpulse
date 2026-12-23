use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{SystemMonitor, SystemSnapshot, list_services, list_startup_items};

pub const MCP_LOCAL_ADDR: &str = "127.0.0.1:47891";
pub const MCP_LOCAL_ENDPOINT: &str = "http://127.0.0.1:47891/mcp";
const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

pub struct McpServerHandle {
    stop_flag: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl McpServerHandle {
    pub fn start(shared_snapshot: Arc<RwLock<Option<SystemSnapshot>>>) -> anyhow::Result<Self> {
        let listener = TcpListener::bind(MCP_LOCAL_ADDR)?;
        listener.set_nonblocking(true)?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);

        let join = thread::Builder::new()
            .name("taskpulse-mcp-http".to_string())
            .spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                            handle_http_client(stream, &shared_snapshot);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(40));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })?;

        Ok(Self {
            stop_flag,
            join: Some(join),
        })
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for McpServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_http_client(
    mut stream: TcpStream,
    shared_snapshot: &Arc<RwLock<Option<SystemSnapshot>>>,
) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        write_http_response(&mut stream, "400 Bad Request", "application/json", b"{}");
        return;
    }
    let method = parts[0];
    let path = parts[1];

    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = v.trim().parse::<usize>().unwrap_or(0);
                }
            }
        }
    }

    if method == "OPTIONS" {
        write_http_response(&mut stream, "204 No Content", "text/plain", b"");
        return;
    }

    if method != "POST" || (path != "/mcp" && path != "/") {
        let body = serde_json::to_vec(&json!({
            "error": "Use POST /mcp with a JSON-RPC 2.0 body"
        }))
        .unwrap_or_default();
        write_http_response(&mut stream, "404 Not Found", "application/json", &body);
        return;
    }

    if content_length > 1024 * 1024 {
        write_http_response(&mut stream, "413 Payload Too Large", "application/json", b"{}");
        return;
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        write_http_response(&mut stream, "400 Bad Request", "application/json", b"{}");
        return;
    }

    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "Parse error" }
            });
            let bytes = serde_json::to_vec(&err).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", "application/json", &bytes);
            return;
        }
    };

    let snap_guard = shared_snapshot.read().unwrap_or_else(|e| e.into_inner());
    match handle_jsonrpc_request(&req, snap_guard.as_ref()) {
        Some(resp) => {
            let bytes = serde_json::to_vec(&resp).unwrap_or_default();
            write_http_response(&mut stream, "200 OK", "application/json", &bytes);
        }
        None => {
            write_http_response(&mut stream, "204 No Content", "application/json", b"");
        }
    }
}

fn write_http_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

/// Runs a local newline-delimited JSON-RPC 2.0 MCP server over stdin/stdout (`rustytasks.exe --mcp`).
pub fn run_mcp_stdio() {
    let mut monitor = SystemMonitor::new(300);
    monitor.set_persist_history(false);
    let mut last_snap = monitor.sample();
    let mut last_refresh = Instant::now();

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let Ok(raw) = line else {
            break;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": "Parse error" }
                });
                let _ = writeln!(out, "{err}");
                let _ = out.flush();
                continue;
            }
        };

        if last_refresh.elapsed() >= Duration::from_secs(1) {
            last_snap = monitor.sample();
            last_refresh = Instant::now();
        }

        if let Some(resp) = handle_jsonrpc_request(&req, Some(&last_snap)) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
}

/// Dispatches a single MCP JSON-RPC 2.0 request against an optional `SystemSnapshot`.
/// Returns `None` for notifications (no `id` or `notifications/*`).
pub fn handle_jsonrpc_request(req: &Value, snapshot: Option<&SystemSnapshot>) -> Option<Value> {
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let id = req.get("id").cloned();

    if method.starts_with("notifications/") || (id.is_none() && method == "initialized") {
        return None;
    }

    let id_val = id.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "RustyTasks",
                "version": crate::CURRENT_VERSION
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": mcp_tools_manifest()
        })),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(tool_name, &args, snapshot) {
                Ok(payload) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                    }]
                })),
                Err(msg) => Ok(json!({
                    "isError": true,
                    "content": [{
                        "type": "text",
                        "text": msg
                    }]
                })),
            }
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    Some(match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": res
        }),
        Err((code, msg)) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": { "code": code, "message": msg }
        }),
    })
}

fn mcp_tools_manifest() -> Value {
    json!([
        {
            "name": "get_system_overview",
            "description": "Resumen en vivo de CPU, memoria, GPU, disco I/O, red y tiempo activo.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_processes",
            "description": "Lista los procesos ordenados por CPU (sin líneas de comandos ni cuentas).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                }
            }
        },
        {
            "name": "get_process",
            "description": "Obtiene detalles seguros de un proceso por pid o name, incluyendo firma digital y títulos de ventana.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pid": { "type": "integer" },
                    "name": { "type": "string" }
                }
            }
        },
        {
            "name": "list_history_metrics",
            "description": "Lista las métricas de historial disponibles, incluyendo claves por adaptador de red.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_history_series",
            "description": "Devuelve una serie temporal de historial; admite adapter para adaptadores de red.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "metric": { "type": "string" },
                    "adapter": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 1800 }
                },
                "required": ["metric"]
            }
        },
        {
            "name": "list_startup",
            "description": "Lista los elementos de inicio y tareas programadas incluyendo su desencadenador.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_services",
            "description": "Lista los servicios de Windows (solo lectura).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                }
            }
        }
    ])
}

fn call_tool(name: &str, args: &Value, snapshot: Option<&SystemSnapshot>) -> Result<Value, String> {
    match name {
        "get_system_overview" => {
            let snap = snapshot.ok_or_else(|| "Sin telemetría disponible todavía".to_string())?;
            let primary_gpu = snap.gpus.first().map(|g| {
                json!({
                    "name": g.name,
                    "vram_used_bytes": g.vram_used_bytes,
                    "vram_total_bytes": g.dedicated_vram_bytes,
                    "vram_percent": g.vram_usage_percent(),
                    "util_percent": snap.sensors.gpu_util_percent,
                })
            });
            Ok(json!({
                "host_name": snap.host_name,
                "os_name": snap.os_name,
                "uptime_secs": snap.uptime_secs,
                "cpu_percent": snap.cpu_total_percent,
                "cpu_frequency_mhz": snap.cpu_frequency_mhz,
                "logical_cores": snap.logical_cores,
                "memory_used_bytes": snap.memory.used_bytes,
                "memory_total_bytes": snap.memory.total_bytes,
                "memory_percent": snap.memory.usage_percent(),
                "disk_io_bytes_per_sec": snap.total_disk_io_bytes_per_sec,
                "net_rx_bytes_per_sec": snap.total_rx_bytes_per_sec,
                "net_tx_bytes_per_sec": snap.total_tx_bytes_per_sec,
                "process_count": snap.processes.len(),
                "gpu": primary_gpu,
            }))
        }
        "list_processes" => {
            let snap = snapshot.ok_or_else(|| "Sin telemetría disponible todavía".to_string())?;
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(25)
                .clamp(1, 200) as usize;

            let mut list: Vec<_> = snap
                .processes
                .iter()
                .filter(|p| {
                    if query.is_empty() {
                        true
                    } else {
                        p.name.to_lowercase().contains(&query)
                            || p.display_name.to_lowercase().contains(&query)
                            || p.pid.to_string() == query
                    }
                })
                .collect();
            list.sort_by(|a, b| {
                b.cpu_percent
                    .total_cmp(&a.cpu_percent)
                    .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
            });
            let items: Vec<Value> = list
                .into_iter()
                .take(limit)
                .map(|p| {
                    json!({
                        "pid": p.pid,
                        "name": p.name,
                        "display_name": p.label(),
                        "cpu_percent": p.cpu_percent,
                        "memory_bytes": p.memory_bytes,
                        "gpu_percent": p.gpu_percent,
                        "is_32bit": p.is_32bit,
                        "is_not_responding": p.is_not_responding,
                        "signature_status": p.signature_status.label(),
                    })
                })
                .collect();
            Ok(json!({ "processes": items }))
        }
        "get_process" => {
            let snap = snapshot.ok_or_else(|| "Sin telemetría disponible todavía".to_string())?;
            let target_pid = args.get("pid").and_then(Value::as_u64).map(|v| v as u32);
            let target_name = args
                .get("name")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty());

            let found = if let Some(pid) = target_pid {
                snap.processes.iter().find(|p| p.pid == pid)
            } else if let Some(ref name) = target_name {
                snap.processes.iter().find(|p| {
                    p.name.to_lowercase() == *name || p.display_name.to_lowercase() == *name
                })
            } else {
                return Err("Se requiere 'pid' o 'name'".to_string());
            };

            let p = found.ok_or_else(|| "Proceso no encontrado".to_string())?;
            let window_titles: Vec<String> = p
                .windows
                .iter()
                .map(|w| w.title.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();

            // Privacy rule: exclude command lines, user accounts, and raw network connections.
            Ok(json!({
                "pid": p.pid,
                "name": p.name,
                "display_name": p.label(),
                "status": p.status,
                "cpu_percent": p.cpu_percent,
                "memory_bytes": p.memory_bytes,
                "gpu_percent": p.gpu_percent,
                "disk_read_bytes": p.disk_read_bytes,
                "disk_write_bytes": p.disk_write_bytes,
                "run_time_secs": p.run_time_secs,
                "is_32bit": p.is_32bit,
                "is_not_responding": p.is_not_responding,
                "signature_status": p.signature_status.label(),
                "signature_signer": p.signature_signer,
                "window_titles": window_titles,
            }))
        }
        "list_history_metrics" => {
            let mut metrics = vec![
                "cpu".to_string(),
                "memory".to_string(),
                "disk_io".to_string(),
                "net_rx".to_string(),
                "net_tx".to_string(),
                "gpu_util".to_string(),
                "gpu_vram".to_string(),
            ];
            let mut adapters = Vec::new();
            if let Some(snap) = snapshot {
                for net in &snap.networks {
                    adapters.push(net.interface_name.clone());
                    metrics.push(format!("net_adapter:{}", net.interface_name));
                }
            }
            Ok(json!({ "metrics": metrics, "adapters": adapters }))
        }
        "get_history_series" => {
            let snap = snapshot.ok_or_else(|| "Sin telemetría disponible todavía".to_string())?;
            let metric = args.get("metric").and_then(Value::as_str).unwrap_or("cpu");
            let adapter = args.get("adapter").and_then(Value::as_str);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(1, 1800) as usize;

            if let Some(adapter_name) = adapter.or_else(|| metric.strip_prefix("net_adapter:")) {
                let net = snap
                    .networks
                    .iter()
                    .find(|n| n.interface_name.eq_ignore_ascii_case(adapter_name))
                    .ok_or_else(|| format!("Adaptador no encontrado: {adapter_name}"))?;
                return Ok(json!({
                    "metric": format!("net_adapter:{}", net.interface_name),
                    "adapter": net.interface_name,
                    "rx_bytes_per_sec": net.rx_bytes_per_sec,
                    "tx_bytes_per_sec": net.tx_bytes_per_sec,
                    "values": [net.rx_bytes_per_sec + net.tx_bytes_per_sec],
                }));
            }

            let h = &snap.history;
            let values: Vec<f64> = match metric {
                "cpu" => take_tail_f32(&h.cpu_percent, limit),
                "memory" => take_tail_f32(&h.memory_percent, limit),
                "disk_io" => take_tail_f64(&h.disk_io_bytes_per_sec, limit),
                "net_rx" => take_tail_f64(&h.net_rx_bytes_per_sec, limit),
                "net_tx" => take_tail_f64(&h.net_tx_bytes_per_sec, limit),
                "gpu_util" => take_tail_f32(&h.gpu_util_percent, limit),
                "gpu_vram" => take_tail_f32(&h.gpu_vram_percent, limit),
                other => return Err(format!("Métrica desconocida: {other}")),
            };
            Ok(json!({
                "metric": metric,
                "count": values.len(),
                "values": values,
            }))
        }
        "list_startup" => {
            let items: Vec<Value> = list_startup_items()
                .into_iter()
                .map(|s| {
                    json!({
                        "name": s.name,
                        "location": s.location,
                        "trigger": s.trigger,
                        "enabled": s.enabled,
                        "command": s.command,
                    })
                })
                .collect();
            Ok(json!({ "startup": items }))
        }
        "list_services" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50)
                .clamp(1, 500) as usize;
            let items: Vec<Value> = list_services()
                .into_iter()
                .filter(|s| {
                    query.is_empty()
                        || s.name.to_lowercase().contains(&query)
                        || s.display_name.to_lowercase().contains(&query)
                })
                .take(limit)
                .map(|s| {
                    json!({
                        "name": s.name,
                        "display_name": s.display_name,
                        "state": s.state,
                        "start_type": s.start_type,
                    })
                })
                .collect();
            Ok(json!({ "services": items }))
        }
        other => Err(format!("Herramienta desconocida: {other}")),
    }
}

fn take_tail_f32(q: &std::collections::VecDeque<f32>, limit: usize) -> Vec<f64> {
    let skip = q.len().saturating_sub(limit);
    q.iter().skip(skip).map(|&v| v as f64).collect()
}

fn take_tail_f64(q: &std::collections::VecDeque<f64>, limit: usize) -> Vec<f64> {
    let skip = q.len().saturating_sub(limit);
    q.iter().skip(skip).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AppWindowInfo, HardwareInfo, HistoryBuffer, MemoryStats, NetworkStats, ProcessEntry,
        ProcessKind, SensorReadings, SignatureStatus, SystemPerfCounters,
    };

    fn sample_snapshot() -> SystemSnapshot {
        let mut history = HistoryBuffer::new(10);
        history.push(21.0, 50.0, 1000.0, 500.0, 200.0);
        history.push(34.0, 52.0, 2000.0, 800.0, 300.0);

        SystemSnapshot {
            host_name: "TEST-PC".to_string(),
            os_name: "Windows 11".to_string(),
            cpu_brand: "Test CPU".to_string(),
            logical_cores: 8,
            physical_cores: Some(4),
            cpu_total_percent: 34.0,
            cpu_frequency_mhz: 3200,
            cores: Vec::new(),
            memory: MemoryStats {
                total_bytes: 16_000_000_000,
                used_bytes: 8_000_000_000,
                available_bytes: 8_000_000_000,
                swap_total_bytes: 0,
                swap_used_bytes: 0,
            },
            disks: Vec::new(),
            networks: vec![NetworkStats {
                interface_name: "Ethernet0".to_string(),
                rx_bytes_per_sec: 800.0,
                tx_bytes_per_sec: 300.0,
                total_rx_bytes: 1000,
                total_tx_bytes: 500,
            }],
            gpus: Vec::new(),
            total_rx_bytes_per_sec: 800.0,
            total_tx_bytes_per_sec: 300.0,
            total_disk_io_bytes_per_sec: 2000.0,
            total_disk_read_bytes_per_sec: 1200.0,
            total_disk_write_bytes_per_sec: 800.0,
            processes: vec![ProcessEntry {
                pid: 777,
                parent_pid: None,
                name: "editor.exe".to_string(),
                display_name: "Super Editor".to_string(),
                exe_path: None,
                command_line: "--secret-token=xyz".to_string(),
                cpu_percent: 12.5,
                memory_bytes: 512_000_000,
                disk_read_bytes: 100,
                disk_write_bytes: 50,
                status: "En ejecución".to_string(),
                run_time_secs: 90,
                is_32bit: true,
                is_elevated_user: false,
                is_not_responding: false,
                signature_status: SignatureStatus::Valid,
                signature_signer: Some("Acme Corp".to_string()),
                kind: ProcessKind::Application,
                windows: vec![
                    AppWindowInfo {
                        hwnd: 1,
                        pid: 777,
                        title: "notes.md - Super Editor".to_string(),
                        is_hung: false,
                    },
                    AppWindowInfo {
                        hwnd: 2,
                        pid: 777,
                        title: "   ".to_string(),
                        is_hung: false,
                    },
                ],
                gpu_percent: 7.2,
                net_bytes_per_sec: 0.0,
            }],
            perf: SystemPerfCounters::default(),
            sensors: SensorReadings::default(),
            hardware: HardwareInfo::default(),
            uptime_secs: 1234,
            history,
        }
    }

    #[test]
    fn mcp_initialize_and_tools_list() {
        let init_req = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" });
        let init_res = handle_jsonrpc_request(&init_req, None).unwrap();
        assert_eq!(init_res["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);

        let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        let list_res = handle_jsonrpc_request(&list_req, None).unwrap();
        let tools = list_res["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 7);
    }

    #[test]
    fn mcp_tools_call_privacy_and_adapter_series() {
        let snap = sample_snapshot();

        let proc_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "get_process", "arguments": { "pid": 777 } }
        });
        let proc_res = handle_jsonrpc_request(&proc_req, Some(&snap)).unwrap();
        let text = proc_res["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed["signature_signer"], "Acme Corp");
        assert_eq!(parsed["is_32bit"], true);
        assert_eq!(parsed["window_titles"], json!(["notes.md - Super Editor"]));
        assert!(!text.contains("--secret-token=xyz"));

        let hist_req = json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "get_history_series", "arguments": { "metric": "net", "adapter": "Ethernet0" } }
        });
        let hist_res = handle_jsonrpc_request(&hist_req, Some(&snap)).unwrap();
        let htext = hist_res["result"]["content"][0]["text"].as_str().unwrap();
        let hparsed: Value = serde_json::from_str(htext).unwrap();
        assert_eq!(hparsed["adapter"], "Ethernet0");
        assert_eq!(hparsed["rx_bytes_per_sec"], 800.0);

        let overview_req = json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "get_system_overview", "arguments": {} }
        });
        let ov_res = handle_jsonrpc_request(&overview_req, Some(&snap)).unwrap();
        assert!(ov_res["result"]["isError"].is_null());

        let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle_jsonrpc_request(&notif, Some(&snap)).is_none());
    }
}

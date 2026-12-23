pub mod actions;
pub mod collector;
pub mod connections;
pub mod file_locks;
pub mod format;
pub mod gpu;
pub mod gpu_proc;
pub mod hardware;
pub mod history_store;
pub mod icons;
pub mod mcp_server;
pub mod pawnio;
pub mod perf_info;
pub mod process_details;
pub mod sensors;
pub mod services;
pub mod settings;
pub mod signatures;
pub mod startup;
pub mod tray;
pub mod updater;
pub mod windows_enum;

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub use actions::{
    PowerPlanPreset, export_diagnostics_report, get_active_power_plan, get_process_affinity,
    is_autostart_enabled, is_process_elevated, is_taskmgr_replaced, open_url,
    open_windows_task_manager, relaunch_as_admin, reveal_in_explorer, set_active_power_plan,
    set_autostart_enabled, set_efficiency_mode, set_process_affinity, set_process_priority,
    set_process_suspended, set_taskmgr_replaced, terminate_pids, terminate_process,
    terminate_process_tree, trim_process_working_sets,
};
pub use collector::SystemMonitor;
pub use connections::list_connections;
pub use file_locks::find_file_lockers;
pub use gpu::{GpuStats, list_gpus};
pub use gpu_proc::{PerProcessGpuCollector, parse_pid_from_gpu_instance_name};
pub use hardware::{
    CpuHardwareInfo, HardwareInfo, MemoryHardwareInfo, MemorySlotInfo, NetworkAdapterInfo,
    NvmeSmartInfo, StorageHardwareInfo, read_hardware_info, read_nvme_smart,
};
pub use history_store::{HistoryRecord, HistoryWriter, history_dir, load_recent_history};
pub use icons::{RawIconBgra, extract_exe_icon_bgra};
pub use mcp_server::{MCP_LOCAL_ENDPOINT, McpServerHandle, handle_jsonrpc_request, run_mcp_stdio};
pub use pawnio::{
    DramTimings, PawnIoSample, PawnIoState, PawnIoStatus, download_pawnio_modules,
    is_pawnio_enabled, pawnio_modules_dir, pawnio_status, reconnect_pawnio, set_pawnio_enabled,
};
pub use perf_info::{SystemPerfCounters, read_perf_counters};
pub use process_details::{ProcessDetails, inspect_process_details, read_exe_display_name};
pub use sensors::{CoreCState, SensorReadings, read_sensors};
pub use services::{
    ServiceEntry, ServiceStartMode, delete_service, extract_service_exe_path, list_services,
    restart_service, set_service_start_mode, start_service, stop_service,
};
pub use settings::{
    AppSettings, ProcessRule, export_settings_backup, import_settings_json, load_settings,
    save_settings, serialize_settings_json, settings_path,
};
pub use signatures::{SignatureInfo, SignatureStatus, SignatureVerifier};
pub use startup::{StartupEntry, StartupKind, list_startup_items, set_startup_enabled};
pub use tray::{
    DwmBackdropKind, TrayController, TrayEvent, TrayWorkArea, hide_main_window,
    is_system_display_off_or_suspended, primary_work_area, set_window_topmost_by_title,
    show_main_window, sync_window_dwm_backdrop, toggle_main_window, toggle_maximize_main_window,
};
pub use updater::{
    CURRENT_VERSION, UpdateCheckOutcome, UpdateReleaseInfo, check_for_updates,
    download_and_prepare_update, is_allowed_download_url, is_newer_version, launch_update_swapper,
    parse_semver,
};
pub use windows_enum::{
    AppWindowInfo, ProcessKind, close_window_hwnd, enumerate_visible_windows, focus_window_hwnd,
    is_windows_system_process, minimize_window_hwnd,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessPriority {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

impl ProcessPriority {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Muy baja",
            Self::BelowNormal => "Baja",
            Self::Normal => "Normal",
            Self::AboveNormal => "Por encima",
            Self::High => "Alta",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortColumn {
    Name,
    Pid,
    Cpu,
    Memory,
    Disk,
    DiskRead,
    DiskWrite,
    Signature,
    Status,
}

pub fn signature_sort_rank(status: SignatureStatus) -> u8 {
    match status {
        SignatureStatus::Invalid => 0,
        SignatureStatus::Unsigned => 1,
        SignatureStatus::Pending => 2,
        SignatureStatus::Valid => 3,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    Ascending,
    Descending,
}

impl SortOrder {
    pub fn toggle(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    pub exe_path: Option<String>,
    #[serde(default)]
    pub command_line: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub status: String,
    pub run_time_secs: u64,
    #[serde(default)]
    pub is_32bit: bool,
    #[serde(default)]
    pub is_elevated_user: bool,
    #[serde(default)]
    pub is_not_responding: bool,
    #[serde(default)]
    pub signature_status: SignatureStatus,
    #[serde(default)]
    pub signature_signer: Option<String>,
    #[serde(default)]
    pub kind: ProcessKind,
    #[serde(default)]
    pub windows: Vec<AppWindowInfo>,
    #[serde(default)]
    pub gpu_percent: f32,
    #[serde(default)]
    pub net_bytes_per_sec: f64,
}

impl ProcessEntry {
    pub fn total_disk_bytes(&self) -> u64 {
        self.disk_read_bytes.saturating_add(self.disk_write_bytes)
    }

    pub fn label(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuCoreUsage {
    pub index: usize,
    pub name: String,
    pub usage_percent: f32,
    pub frequency_mhz: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryStats {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
}

impl MemoryStats {
    pub fn usage_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskStats {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub kind: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub is_removable: bool,
}

impl DiskStats {
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.available_bytes)
    }

    pub fn usage_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes() as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStats {
    pub interface_name: String,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionProto {
    Tcp,
    Udp,
}

impl ConnectionProto {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionEntry {
    pub protocol: ConnectionProto,
    pub local_addr: String,
    pub local_port: u16,
    pub remote_addr: String,
    pub remote_port: u16,
    pub state: String,
    pub pid: u32,
    pub process_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileLocker {
    pub pid: u32,
    pub app_name: String,
    pub service_name: Option<String>,
    pub app_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPeakPoint {
    pub cpu_percent: f32,
    pub memory_percent: f32,
    pub top_process_name: String,
    pub top_process_cpu: f32,
    pub top_mem_name: String,
    pub top_mem_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryProcessSnapshot {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub disk_bytes_per_sec: f64,
    pub status: String,
    #[serde(default)]
    pub is_32bit: bool,
    #[serde(default)]
    pub signature_status: SignatureStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryBuffer {
    pub capacity: usize,
    pub cpu_percent: VecDeque<f32>,
    pub cpu_kernel_percent: VecDeque<f32>,
    pub cpu_freq_ghz: VecDeque<f32>,
    pub memory_percent: VecDeque<f32>,
    pub memory_used_bytes: VecDeque<u64>,
    pub disk_io_bytes_per_sec: VecDeque<f64>,
    pub disk_read_bytes_per_sec: VecDeque<f64>,
    pub disk_write_bytes_per_sec: VecDeque<f64>,
    pub net_rx_bytes_per_sec: VecDeque<f64>,
    pub net_tx_bytes_per_sec: VecDeque<f64>,
    pub cpu_temp_c: VecDeque<f32>,
    pub gpu_vram_percent: VecDeque<f32>,
    pub gpu_util_percent: VecDeque<f32>,
    pub gpu_temp_c: VecDeque<f32>,
    pub per_core_percent: Vec<VecDeque<f32>>,
    pub peaks: VecDeque<HistoryPeakPoint>,
    pub timestamps: VecDeque<String>,
    pub oldest_timestamp: Option<String>,
    pub sample_top_processes: VecDeque<Vec<HistoryProcessSnapshot>>,
}

impl HistoryBuffer {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            cpu_percent: VecDeque::with_capacity(cap),
            cpu_kernel_percent: VecDeque::with_capacity(cap),
            cpu_freq_ghz: VecDeque::with_capacity(cap),
            memory_percent: VecDeque::with_capacity(cap),
            memory_used_bytes: VecDeque::with_capacity(cap),
            disk_io_bytes_per_sec: VecDeque::with_capacity(cap),
            disk_read_bytes_per_sec: VecDeque::with_capacity(cap),
            disk_write_bytes_per_sec: VecDeque::with_capacity(cap),
            net_rx_bytes_per_sec: VecDeque::with_capacity(cap),
            net_tx_bytes_per_sec: VecDeque::with_capacity(cap),
            cpu_temp_c: VecDeque::with_capacity(cap),
            gpu_vram_percent: VecDeque::with_capacity(cap),
            gpu_util_percent: VecDeque::with_capacity(cap),
            gpu_temp_c: VecDeque::with_capacity(cap),
            per_core_percent: Vec::new(),
            peaks: VecDeque::with_capacity(cap),
            timestamps: VecDeque::with_capacity(cap),
            oldest_timestamp: None,
            sample_top_processes: VecDeque::with_capacity(cap),
        }
    }

    pub fn push(&mut self, cpu: f32, mem: f32, disk_io: f64, net_rx: f64, net_tx: f64) {
        push_bounded(&mut self.cpu_percent, self.capacity, cpu.clamp(0.0, 100.0));
        push_bounded(
            &mut self.memory_percent,
            self.capacity,
            mem.clamp(0.0, 100.0),
        );
        push_bounded(
            &mut self.disk_io_bytes_per_sec,
            self.capacity,
            disk_io.max(0.0),
        );
        push_bounded(&mut self.net_rx_bytes_per_sec, self.capacity, net_rx.max(0.0));
        push_bounded(&mut self.net_tx_bytes_per_sec, self.capacity, net_tx.max(0.0));
    }

    pub fn push_gpu_vram(&mut self, vram_percent: f32) {
        push_bounded(
            &mut self.gpu_vram_percent,
            self.capacity,
            vram_percent.clamp(0.0, 100.0),
        );
    }

    pub fn push_cpu_details(&mut self, kernel_pct: f32, freq_ghz: f32) {
        push_bounded(
            &mut self.cpu_kernel_percent,
            self.capacity,
            kernel_pct.clamp(0.0, 100.0),
        );
        push_bounded(&mut self.cpu_freq_ghz, self.capacity, freq_ghz.clamp(0.0, 10.0));
    }

    pub fn push_telemetry_extras(
        &mut self,
        disk_read_bps: f64,
        disk_write_bps: f64,
        cpu_temp: Option<f32>,
        gpu_util: Option<f32>,
        gpu_temp: Option<f32>,
    ) {
        push_bounded(
            &mut self.disk_read_bytes_per_sec,
            self.capacity,
            disk_read_bps.max(0.0),
        );
        push_bounded(
            &mut self.disk_write_bytes_per_sec,
            self.capacity,
            disk_write_bps.max(0.0),
        );
        if let Some(t) = cpu_temp {
            push_bounded(&mut self.cpu_temp_c, self.capacity, t.clamp(0.0, 130.0));
        }
        if let Some(u) = gpu_util {
            push_bounded(&mut self.gpu_util_percent, self.capacity, u.clamp(0.0, 100.0));
        }
        if let Some(gt) = gpu_temp {
            push_bounded(&mut self.gpu_temp_c, self.capacity, gt.clamp(0.0, 130.0));
        }
    }

    pub fn push_cores(&mut self, cores: &[CpuCoreUsage]) {
        if self.per_core_percent.len() != cores.len() {
            self.per_core_percent = vec![VecDeque::with_capacity(30); cores.len()];
        }
        let core_cap = self.capacity.min(30);
        for (queue, core) in self.per_core_percent.iter_mut().zip(cores.iter()) {
            push_bounded(queue, core_cap, core.usage_percent.clamp(0.0, 100.0));
        }
    }

    pub fn push_peak(&mut self, peak: HistoryPeakPoint) {
        push_bounded(&mut self.peaks, self.capacity, peak);
    }

    pub fn push_metadata(
        &mut self,
        hms: String,
        date_hm: String,
        mem_used_bytes: u64,
        top_procs: Vec<HistoryProcessSnapshot>,
    ) {
        if self.oldest_timestamp.is_none() {
            self.oldest_timestamp = Some(date_hm);
        }
        push_bounded(&mut self.timestamps, self.capacity, hms);
        push_bounded(&mut self.memory_used_bytes, self.capacity, mem_used_bytes);
        push_bounded(&mut self.sample_top_processes, self.capacity, top_procs);
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        let cap = capacity.max(60);
        self.capacity = cap;
        trim_front(&mut self.cpu_percent, cap);
        trim_front(&mut self.cpu_kernel_percent, cap);
        trim_front(&mut self.cpu_freq_ghz, cap);
        trim_front(&mut self.memory_percent, cap);
        trim_front(&mut self.memory_used_bytes, cap);
        trim_front(&mut self.disk_io_bytes_per_sec, cap);
        trim_front(&mut self.disk_read_bytes_per_sec, cap);
        trim_front(&mut self.disk_write_bytes_per_sec, cap);
        trim_front(&mut self.net_rx_bytes_per_sec, cap);
        trim_front(&mut self.net_tx_bytes_per_sec, cap);
        trim_front(&mut self.cpu_temp_c, cap);
        trim_front(&mut self.gpu_vram_percent, cap);
        trim_front(&mut self.gpu_util_percent, cap);
        trim_front(&mut self.gpu_temp_c, cap);
        let core_cap = cap.min(30);
        for q in &mut self.per_core_percent {
            trim_front(q, core_cap);
        }
        trim_front(&mut self.peaks, cap);
        trim_front(&mut self.timestamps, cap);
        trim_front(&mut self.sample_top_processes, cap);
    }

    pub fn clear(&mut self) {
        self.cpu_percent.clear();
        self.cpu_kernel_percent.clear();
        self.cpu_freq_ghz.clear();
        self.memory_percent.clear();
        self.memory_used_bytes.clear();
        self.disk_io_bytes_per_sec.clear();
        self.disk_read_bytes_per_sec.clear();
        self.disk_write_bytes_per_sec.clear();
        self.net_rx_bytes_per_sec.clear();
        self.net_tx_bytes_per_sec.clear();
        self.cpu_temp_c.clear();
        self.gpu_vram_percent.clear();
        self.gpu_util_percent.clear();
        self.gpu_temp_c.clear();
        for q in &mut self.per_core_percent {
            q.clear();
        }
        self.peaks.clear();
        self.timestamps.clear();
        self.oldest_timestamp = None;
        self.sample_top_processes.clear();
    }
}

fn push_bounded<T>(queue: &mut VecDeque<T>, capacity: usize, value: T) {
    if queue.len() >= capacity {
        queue.pop_front();
    }
    queue.push_back(value);
}

fn trim_front<T>(queue: &mut VecDeque<T>, max_len: usize) {
    while queue.len() > max_len {
        queue.pop_front();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub host_name: String,
    pub os_name: String,
    pub cpu_brand: String,
    pub logical_cores: usize,
    pub physical_cores: Option<usize>,
    pub cpu_total_percent: f32,
    pub cpu_frequency_mhz: u64,
    pub cores: Vec<CpuCoreUsage>,
    pub memory: MemoryStats,
    pub disks: Vec<DiskStats>,
    pub networks: Vec<NetworkStats>,
    pub gpus: Vec<GpuStats>,
    pub total_rx_bytes_per_sec: f64,
    pub total_tx_bytes_per_sec: f64,
    pub total_disk_io_bytes_per_sec: f64,
    pub total_disk_read_bytes_per_sec: f64,
    pub total_disk_write_bytes_per_sec: f64,
    pub processes: Vec<ProcessEntry>,
    pub perf: SystemPerfCounters,
    pub sensors: SensorReadings,
    pub hardware: HardwareInfo,
    pub uptime_secs: u64,
    pub history: HistoryBuffer,
}

/// Matches `query` (supporting `|` OR-separated keywords) against any haystack string.
pub fn matches_multi_query(haystacks: &[&str], query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let tokens: Vec<String> = trimmed
        .split('|')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return true;
    }
    tokens.iter().any(|tok| {
        haystacks
            .iter()
            .any(|h| h.to_lowercase().contains(tok.as_str()))
    })
}

/// Filters and sorts a slice of processes for table display.
/// Supports `|` OR-keywords, searches friendly name, exe name, PID, path, open window titles,
/// and full command line (skipping digit-only tokens when matching command lines).
pub fn filter_and_sort_processes(
    processes: &[ProcessEntry],
    query: &str,
    sort_by: SortColumn,
    order: SortOrder,
) -> Vec<ProcessEntry> {
    let tokens: Vec<String> = query
        .trim()
        .split('|')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let mut filtered: Vec<ProcessEntry> = processes
        .iter()
        .filter(|proc_item| {
            if tokens.is_empty() {
                return true;
            }
            let pid_str = proc_item.pid.to_string();
            tokens.iter().any(|needle| {
                let digits_only = needle.chars().all(|c| c.is_ascii_digit());
                proc_item.label().to_lowercase().contains(needle)
                    || proc_item.name.to_lowercase().contains(needle)
                    || pid_str.contains(needle)
                    || proc_item
                        .exe_path
                        .as_deref()
                        .is_some_and(|p| p.to_lowercase().contains(needle))
                    || proc_item
                        .windows
                        .iter()
                        .any(|w| w.title.to_lowercase().contains(needle))
                    || (!digits_only
                        && !proc_item.command_line.is_empty()
                        && proc_item.command_line.to_lowercase().contains(needle))
            })
        })
        .cloned()
        .collect();

    filtered.sort_by(|a, b| {
        let ord = match sort_by {
            SortColumn::Name => a
                .label()
                .to_lowercase()
                .cmp(&b.label().to_lowercase())
                .then_with(|| a.pid.cmp(&b.pid)),
            SortColumn::Pid => a.pid.cmp(&b.pid),
            SortColumn::Cpu => a
                .cpu_percent
                .total_cmp(&b.cpu_percent)
                .then_with(|| a.memory_bytes.cmp(&b.memory_bytes)),
            SortColumn::Memory => a
                .memory_bytes
                .cmp(&b.memory_bytes)
                .then_with(|| a.pid.cmp(&b.pid)),
            SortColumn::Disk => a
                .total_disk_bytes()
                .cmp(&b.total_disk_bytes())
                .then_with(|| a.pid.cmp(&b.pid)),
            SortColumn::DiskRead => a
                .disk_read_bytes
                .cmp(&b.disk_read_bytes)
                .then_with(|| a.pid.cmp(&b.pid)),
            SortColumn::DiskWrite => a
                .disk_write_bytes
                .cmp(&b.disk_write_bytes)
                .then_with(|| a.pid.cmp(&b.pid)),
            SortColumn::Signature => signature_sort_rank(a.signature_status)
                .cmp(&signature_sort_rank(b.signature_status))
                .then_with(|| a.label().to_lowercase().cmp(&b.label().to_lowercase()))
                .then_with(|| a.pid.cmp(&b.pid)),
            SortColumn::Status => a.status.cmp(&b.status).then_with(|| a.pid.cmp(&b.pid)),
        };

        match order {
            SortOrder::Ascending => ord,
            SortOrder::Descending => ord.reverse(),
        }
    });

    filtered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_process(pid: u32, name: &str, cpu: f32, mem: u64) -> ProcessEntry {
        ProcessEntry {
            pid,
            parent_pid: None,
            name: name.to_string(),
            display_name: String::new(),
            exe_path: Some(format!(r"C:\Apps\{name}.exe")),
            command_line: String::new(),
            cpu_percent: cpu,
            memory_bytes: mem,
            disk_read_bytes: 100,
            disk_write_bytes: 200,
            status: "En ejecución".to_string(),
            run_time_secs: 42,
            is_32bit: false,
            is_elevated_user: false,
            is_not_responding: false,
            signature_status: SignatureStatus::Pending,
            signature_signer: None,
            kind: ProcessKind::Background,
            windows: Vec::new(),
            gpu_percent: 0.0,
            net_bytes_per_sec: 0.0,
        }
    }

    #[test]
    fn filter_supports_or_keywords_and_skips_digits_in_cmdline() {
        let mut a = sample_process(10, "node.exe", 1.0, 1000);
        a.command_line = "node server-999.js --port 8080".to_string();
        let b = sample_process(20, "python.exe", 2.0, 2000);
        let c = sample_process(30, "notepad.exe", 3.0, 3000);
        let list = vec![a, b, c];

        let or_hit = filter_and_sort_processes(&list, "python | server-999", SortColumn::Pid, SortOrder::Ascending);
        assert_eq!(or_hit.len(), 2);

        let digit_skip = filter_and_sort_processes(&list, "8080", SortColumn::Pid, SortOrder::Ascending);
        assert!(digit_skip.is_empty());

        assert!(matches_multi_query(&["Servicio de red", "spooler"], "audio | spool"));
        assert!(!matches_multi_query(&["Servicio de red"], "audio | video"));
    }

    #[test]
    fn process_entry_label_and_filter_use_display_name() {
        let mut p = sample_process(505, "chrome.exe", 5.0, 100_000);
        assert_eq!(p.label(), "chrome.exe");
        p.display_name = "Google Chrome".to_string();
        assert_eq!(p.label(), "Google Chrome");
        let list = vec![p];
        let hit = filter_and_sort_processes(&list, "google", SortColumn::Name, SortOrder::Ascending);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].pid, 505);
    }

    #[test]
    fn history_buffer_set_capacity_trims_oldest() {
        let mut buf = HistoryBuffer::new(120);
        for i in 0..90 {
            buf.push(i as f32, 50.0, 0.0, 0.0, 0.0);
        }
        assert_eq!(buf.cpu_percent.len(), 90);
        buf.set_capacity(60);
        assert_eq!(buf.capacity, 60);
        assert_eq!(buf.cpu_percent.len(), 60);
        assert_eq!(buf.cpu_percent.front().copied(), Some(30.0));
    }

    #[test]
    fn history_buffer_caps_at_capacity() {
        let mut buf = HistoryBuffer::new(3);
        for i in 1..=5 {
            buf.push(i as f32 * 10.0, 50.0, 4096.0, 100.0, 200.0);
            buf.push_gpu_vram(i as f32 * 5.0);
            buf.push_cores(&[CpuCoreUsage {
                index: 0,
                name: "Núcleo 0".to_string(),
                usage_percent: i as f32 * 12.0,
                frequency_mhz: 3600,
            }]);
        }
        assert_eq!(buf.cpu_percent.len(), 3);
        assert_eq!(buf.cpu_percent.front().copied(), Some(30.0));
        assert_eq!(buf.cpu_percent.back().copied(), Some(50.0));
        assert_eq!(buf.disk_io_bytes_per_sec.len(), 3);
        assert_eq!(buf.gpu_vram_percent.len(), 3);
        assert_eq!(buf.per_core_percent.len(), 1);
        assert_eq!(buf.per_core_percent[0].len(), 3);
    }

    #[test]
    fn filter_and_sort_processes_matches_name_and_pid() {
        let list = vec![
            sample_process(101, "alpha.exe", 2.0, 10_000),
            sample_process(202, "beta.exe", 25.0, 5_000),
            sample_process(303, "gamma.exe", 10.0, 20_000),
        ];

        let by_cpu = filter_and_sort_processes(&list, "", SortColumn::Cpu, SortOrder::Descending);
        assert_eq!(by_cpu[0].pid, 202);
        assert_eq!(by_cpu[1].pid, 303);

        let by_pid = filter_and_sort_processes(&list, "303", SortColumn::Pid, SortOrder::Ascending);
        assert_eq!(by_pid.len(), 1);
        assert_eq!(by_pid[0].name, "gamma.exe");
    }

    #[test]
    fn filter_and_sort_supports_disk_read_write_and_signature() {
        let mut p1 = sample_process(1, "valid.exe", 0.0, 100);
        p1.disk_read_bytes = 50;
        p1.disk_write_bytes = 900;
        p1.signature_status = SignatureStatus::Valid;

        let mut p2 = sample_process(2, "unsigned.exe", 0.0, 100);
        p2.disk_read_bytes = 500;
        p2.disk_write_bytes = 100;
        p2.signature_status = SignatureStatus::Unsigned;

        let mut p3 = sample_process(3, "invalid.exe", 0.0, 100);
        p3.disk_read_bytes = 250;
        p3.disk_write_bytes = 400;
        p3.signature_status = SignatureStatus::Invalid;

        let list = vec![p1, p2, p3];

        let by_read =
            filter_and_sort_processes(&list, "", SortColumn::DiskRead, SortOrder::Descending);
        assert_eq!(by_read.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![2, 3, 1]);

        let by_write =
            filter_and_sort_processes(&list, "", SortColumn::DiskWrite, SortOrder::Descending);
        assert_eq!(by_write.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![1, 3, 2]);

        let by_sig =
            filter_and_sort_processes(&list, "", SortColumn::Signature, SortOrder::Ascending);
        assert_eq!(by_sig.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![3, 2, 1]);
    }
}

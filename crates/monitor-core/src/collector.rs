use std::collections::{HashMap, HashSet};
use std::time::Instant;

use sysinfo::{
    CpuRefreshKind, DiskKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessStatus, ProcessesToUpdate, RefreshKind, System, UpdateKind,
};

use crate::history_store::{self, HistoryRecord, HistoryWriter};
use crate::{
    CpuCoreUsage, DiskStats, HistoryBuffer, HistoryPeakPoint, HistoryProcessSnapshot, MemoryStats,
    NetworkStats, PerProcessGpuCollector, ProcessEntry, ProcessKind, SignatureVerifier,
    SystemSnapshot, enumerate_visible_windows, is_windows_system_process, list_gpus,
    read_exe_display_name, read_hardware_info, read_perf_counters, read_sensors,
};

pub struct SystemMonitor {
    system: System,
    disks: Disks,
    networks: Networks,
    history: HistoryBuffer,
    record_history: bool,
    persist_history: bool,
    history_writer: Option<HistoryWriter>,
    gpu_proc_collector: PerProcessGpuCollector,
    cached_gpus: Vec<crate::GpuStats>,
    sample_tick: u64,
    last_sample: Instant,
    initialized: bool,
    exe_display_name_cache: HashMap<String, Option<String>>,
    pid_flags_cache: HashMap<u32, (bool, bool)>,
    sig_verifier: SignatureVerifier,
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new(900)
    }
}

impl SystemMonitor {
    pub fn new(history_capacity: usize) -> Self {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything());

        let mut system = System::new_with_specifics(refresh);
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        let mut history = HistoryBuffer::new(history_capacity);
        for rec in history_store::load_recent_history(history_capacity) {
            history.push(
                rec.cpu_pct,
                rec.mem_pct,
                rec.disk_io_bps,
                rec.net_rx_bps,
                rec.net_tx_bps,
            );
            history.push_gpu_vram(rec.gpu_vram_pct);
            history.push_telemetry_extras(
                rec.disk_read_bps,
                rec.disk_write_bps,
                rec.cpu_temp_c,
                Some(rec.gpu_util_pct),
                rec.gpu_temp_c,
            );
            history.push_metadata(
                rec.hms_label(),
                rec.date_hm_label(),
                rec.mem_used_bytes,
                rec.top_procs,
            );
        }

        Self {
            system,
            disks,
            networks,
            history,
            record_history: true,
            persist_history: true,
            history_writer: Some(HistoryWriter::new()),
            gpu_proc_collector: PerProcessGpuCollector::new(),
            cached_gpus: Vec::new(),
            sample_tick: 0,
            last_sample: Instant::now(),
            initialized: false,
            exe_display_name_cache: HashMap::new(),
            pid_flags_cache: HashMap::new(),
            sig_verifier: SignatureVerifier::new(),
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn set_record_history(&mut self, enabled: bool) {
        self.record_history = enabled;
    }

    pub fn set_persist_history(&mut self, enabled: bool) {
        self.persist_history = enabled;
    }

    pub fn set_history_capacity(&mut self, capacity: usize) {
        self.history.set_capacity(capacity);
    }

    /// Samples system CPU, memory, disks, network, and processes into a snapshot.
    pub fn sample(&mut self) -> SystemSnapshot {
        let elapsed_secs = if self.initialized {
            self.last_sample.elapsed().as_secs_f64().max(0.05)
        } else {
            self.initialized = true;
            1.0
        };
        self.last_sample = Instant::now();

        self.system.refresh_cpu_all();
        self.system.refresh_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        if self.sample_tick == 0 || self.sample_tick.is_multiple_of(5) {
            self.disks.refresh(true);
        }
        self.networks.refresh(true);

        let cpus = self.system.cpus();
        let logical_cores = cpus.len().max(1);
        let cpu_total_percent = self.system.global_cpu_usage().clamp(0.0, 100.0);
        let cpu_brand = cpus
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "CPU".to_string());
        let cpu_frequency_mhz = if cpus.is_empty() {
            0
        } else {
            cpus.iter().map(|c| c.frequency()).sum::<u64>() / cpus.len() as u64
        };

        let cores: Vec<CpuCoreUsage> = cpus
            .iter()
            .enumerate()
            .map(|(index, cpu)| CpuCoreUsage {
                index,
                name: format!("Núcleo {}", index),
                usage_percent: cpu.cpu_usage().clamp(0.0, 100.0),
                frequency_mhz: cpu.frequency(),
            })
            .collect();

        let memory = MemoryStats {
            total_bytes: self.system.total_memory(),
            used_bytes: self.system.used_memory(),
            available_bytes: self.system.available_memory(),
            swap_total_bytes: self.system.total_swap(),
            swap_used_bytes: self.system.used_swap(),
        };

        let disks = self
            .disks
            .iter()
            .map(|disk| DiskStats {
                name: disk.name().to_string_lossy().to_string(),
                mount_point: disk.mount_point().to_string_lossy().to_string(),
                file_system: disk.file_system().to_string_lossy().to_string(),
                kind: match disk.kind() {
                    DiskKind::SSD => "SSD".to_string(),
                    DiskKind::HDD => "HDD".to_string(),
                    DiskKind::Unknown(_) => "Disco".to_string(),
                },
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
                is_removable: disk.is_removable(),
            })
            .collect();

        let mut total_rx_bytes_per_sec = 0.0;
        let mut total_tx_bytes_per_sec = 0.0;
        let mut networks: Vec<NetworkStats> = self
            .networks
            .iter()
            .map(|(name, data)| {
                let rx_rate = data.received() as f64 / elapsed_secs;
                let tx_rate = data.transmitted() as f64 / elapsed_secs;
                total_rx_bytes_per_sec += rx_rate;
                total_tx_bytes_per_sec += tx_rate;
                NetworkStats {
                    interface_name: name.clone(),
                    rx_bytes_per_sec: rx_rate,
                    tx_bytes_per_sec: tx_rate,
                    total_rx_bytes: data.total_received(),
                    total_tx_bytes: data.total_transmitted(),
                }
            })
            .collect();
        networks.sort_by(|a, b| a.interface_name.cmp(&b.interface_name));

        let mut total_disk_read_bytes: u64 = 0;
        let mut total_disk_write_bytes: u64 = 0;
        let mut top_cpu_name = String::from("—");
        let mut top_cpu_val = -1.0_f32;
        let mut top_mem_name = String::from("—");
        let mut top_mem_bytes = 0u64;
        let mut windows_by_pid = enumerate_visible_windows();
        let cpu_busy = cpu_total_percent > 75.0;
        self.sample_tick = self.sample_tick.wrapping_add(1);
        let gpu_by_pid = if self.sample_tick.is_multiple_of(2) {
            self.gpu_proc_collector.sample()
        } else {
            self.gpu_proc_collector.cached()
        };
        let mut live_pids: HashSet<u32> = HashSet::with_capacity(self.system.processes().len());

        let processes: Vec<ProcessEntry> = self
            .system
            .processes()
            .iter()
            .map(|(pid, process)| {
                let pid_u32 = pid.as_u32();
                live_pids.insert(pid_u32);
                let disk_usage = process.disk_usage();
                total_disk_read_bytes = total_disk_read_bytes.saturating_add(disk_usage.read_bytes);
                total_disk_write_bytes =
                    total_disk_write_bytes.saturating_add(disk_usage.written_bytes);
                // sysinfo reports unnormalized per-core %; normalize to total system capacity.
                let cpu_percent =
                    (process.cpu_usage() / logical_cores as f32).clamp(0.0, 100.0);
                let name = process.name().to_string_lossy().to_string();
                let exe_path = process
                    .exe()
                    .map(|path| path.to_string_lossy().to_string());
                let command_line = process
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                let display_name = if let Some(ref path) = exe_path {
                    self.exe_display_name_cache
                        .entry(path.clone())
                        .or_insert_with(|| read_exe_display_name(path))
                        .clone()
                        .unwrap_or_else(|| name.clone())
                } else {
                    name.clone()
                };
                let (is_32bit, is_elevated_user) = *self
                    .pid_flags_cache
                    .entry(pid_u32)
                    .or_insert_with(|| probe_pid_arch_and_elevation(pid_u32));
                let sig_info = if let Some(ref path) = exe_path {
                    self.sig_verifier.lookup_or_queue(path, cpu_busy)
                } else {
                    crate::SignatureInfo::default()
                };
                let windows = windows_by_pid.remove(&pid_u32).unwrap_or_default();
                let is_not_responding = windows.iter().any(|w| w.is_hung);
                let is_sys = is_windows_system_process(pid_u32, &name);
                let kind = if !windows.is_empty() {
                    ProcessKind::Application
                } else if is_sys {
                    ProcessKind::WindowsSystem
                } else {
                    ProcessKind::Background
                };
                let memory_bytes = process.memory();

                if cpu_percent > top_cpu_val && !name.eq_ignore_ascii_case("System Idle Process") {
                    top_cpu_val = cpu_percent;
                    top_cpu_name = display_name.clone();
                }
                if memory_bytes > top_mem_bytes {
                    top_mem_bytes = memory_bytes;
                    top_mem_name = display_name.clone();
                }

                ProcessEntry {
                    pid: pid_u32,
                    parent_pid: process.parent().map(|p| p.as_u32()),
                    name,
                    display_name,
                    exe_path,
                    command_line,
                    cpu_percent,
                    memory_bytes,
                    disk_read_bytes: disk_usage.read_bytes,
                    disk_write_bytes: disk_usage.written_bytes,
                    status: format_process_status(process.status()),
                    run_time_secs: process.run_time(),
                    is_32bit,
                    is_elevated_user: is_elevated_user && !is_sys,
                    is_not_responding,
                    signature_status: sig_info.status,
                    signature_signer: sig_info.signer,
                    kind,
                    windows,
                    gpu_percent: gpu_by_pid.get(&pid_u32).copied().unwrap_or(0.0),
                    net_bytes_per_sec: 0.0,
                }
            })
            .collect();
        self.pid_flags_cache.retain(|pid, _| live_pids.contains(pid));

        let total_disk_read_bytes_per_sec = total_disk_read_bytes as f64 / elapsed_secs;
        let total_disk_write_bytes_per_sec = total_disk_write_bytes as f64 / elapsed_secs;
        let total_disk_io_bytes_per_sec =
            total_disk_read_bytes_per_sec + total_disk_write_bytes_per_sec;
        if self.sample_tick == 1 || self.sample_tick.is_multiple_of(2) {
            self.cached_gpus = list_gpus();
        }
        let gpus = self.cached_gpus.clone();
        let perf = read_perf_counters();
        let sensors = read_sensors();
        let hardware = read_hardware_info();
        let primary_vram_pct = gpus
            .first()
            .map(|g| g.vram_usage_percent())
            .unwrap_or(0.0);
        let mem_pct = memory.usage_percent();

        if self.record_history {
            self.history.push(
                cpu_total_percent,
                mem_pct,
                total_disk_io_bytes_per_sec,
                total_rx_bytes_per_sec,
                total_tx_bytes_per_sec,
            );
            self.history.push_gpu_vram(primary_vram_pct);
            let live_mhz = sensors
                .cpu_live_freq_mhz
                .unwrap_or(cpu_frequency_mhz as u32);
            self.history
                .push_cpu_details(sensors.cpu_kernel_percent, live_mhz as f32 / 1000.0);
            self.history.push_telemetry_extras(
                total_disk_read_bytes_per_sec,
                total_disk_write_bytes_per_sec,
                sensors.cpu_temp_c,
                sensors.gpu_util_percent.map(|v| v as f32),
                sensors.gpu_temp_c,
            );
            self.history.push_cores(&cores);
            self.history.push_peak(HistoryPeakPoint {
                cpu_percent: cpu_total_percent,
                memory_percent: mem_pct,
                top_process_name: top_cpu_name,
                top_process_cpu: top_cpu_val.max(0.0),
                top_mem_name,
                top_mem_bytes,
            });

            let mut ranked: Vec<&ProcessEntry> = processes
                .iter()
                .filter(|p| !p.name.eq_ignore_ascii_case("System Idle Process"))
                .collect();
            ranked.sort_by(|a, b| {
                b.cpu_percent
                    .total_cmp(&a.cpu_percent)
                    .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
            });
            let top_procs: Vec<HistoryProcessSnapshot> = ranked
                .into_iter()
                .take(15)
                .map(|p| HistoryProcessSnapshot {
                    pid: p.pid,
                    name: p.label().to_string(),
                    exe_path: p.exe_path.clone(),
                    cpu_percent: p.cpu_percent,
                    memory_bytes: p.memory_bytes,
                    disk_bytes_per_sec: p.total_disk_bytes() as f64 / elapsed_secs,
                    status: p.status.clone(),
                    is_32bit: p.is_32bit,
                    signature_status: p.signature_status,
                })
                .collect();
            let (hms, date_hm) = local_time_strings();
            if self.persist_history
                && let Some(ref writer) = self.history_writer
            {
                writer.push(HistoryRecord {
                    ts_secs: history_store::now_unix_secs(),
                    cpu_pct: cpu_total_percent,
                    mem_pct,
                    mem_used_bytes: memory.used_bytes,
                    disk_io_bps: total_disk_io_bytes_per_sec,
                    disk_read_bps: total_disk_read_bytes_per_sec,
                    disk_write_bps: total_disk_write_bytes_per_sec,
                    net_rx_bps: total_rx_bytes_per_sec,
                    net_tx_bps: total_tx_bytes_per_sec,
                    gpu_util_pct: sensors.gpu_util_percent.map(|v| v as f32).unwrap_or(0.0),
                    gpu_vram_pct: primary_vram_pct,
                    cpu_temp_c: sensors.cpu_temp_c,
                    gpu_temp_c: sensors.gpu_temp_c,
                    top_procs: top_procs.clone(),
                });
            }
            self.history
                .push_metadata(hms, date_hm, memory.used_bytes, top_procs);
        }

        SystemSnapshot {
            host_name: System::host_name().unwrap_or_else(|| "Windows".to_string()),
            os_name: System::long_os_version().unwrap_or_else(|| "Windows".to_string()),
            cpu_brand,
            logical_cores,
            physical_cores: System::physical_core_count(),
            cpu_total_percent,
            cpu_frequency_mhz,
            cores,
            memory,
            disks,
            networks,
            gpus,
            total_rx_bytes_per_sec,
            total_tx_bytes_per_sec,
            total_disk_io_bytes_per_sec,
            total_disk_read_bytes_per_sec,
            total_disk_write_bytes_per_sec,
            processes,
            perf,
            sensors,
            hardware,
            uptime_secs: System::uptime(),
            history: self.history.clone(),
        }
    }
}

fn format_process_status(status: ProcessStatus) -> String {
    match status {
        ProcessStatus::Run => "En ejecución",
        ProcessStatus::Sleep => "En espera",
        ProcessStatus::Idle => "Inactivo",
        ProcessStatus::Stop => "Detenido",
        ProcessStatus::Zombie => "Zombi",
        ProcessStatus::Dead => "Finalizado",
        _ => "Activo",
    }
    .to_string()
}

fn local_time_strings() -> (String, String) {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st = unsafe { GetLocalTime() };
        let hms = format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond);
        let date_hm = format!(
            "{:02}/{:02}, {:02}:{:02}",
            st.wDay, st.wMonth, st.wHour, st.wMinute
        );
        (hms, date_hm)
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let day_secs = secs % 86_400;
        let h = day_secs / 3600;
        let m = (day_secs % 3600) / 60;
        let s = day_secs % 60;
        (format!("{h:02}:{m:02}:{s:02}"), format!("{h:02}:{m:02}"))
    }
}

fn probe_pid_arch_and_elevation(pid: u32) -> (bool, bool) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_ELEVATION,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenElevation, TokenIntegrityLevel,
        };
        use windows::Win32::System::SystemInformation::{
            IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_I386,
        };
        use windows::Win32::System::Threading::{
            IsWow64Process2, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        if pid <= 4 {
            return (false, false);
        }
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return (false, false);
            };
            let mut proc_machine = IMAGE_FILE_MACHINE::default();
            let mut native_machine = IMAGE_FILE_MACHINE::default();
            let is_32bit = IsWow64Process2(handle, &mut proc_machine, Some(&mut native_machine))
                .is_ok()
                && proc_machine == IMAGE_FILE_MACHINE_I386;

            let mut is_elevated_user = false;
            let mut token = HANDLE::default();
            if OpenProcessToken(handle, TOKEN_QUERY, &mut token).is_ok() {
                let mut elev = TOKEN_ELEVATION::default();
                let mut ret_len = 0u32;
                let elev_ok = GetTokenInformation(
                    token,
                    TokenElevation,
                    Some((&mut elev as *mut TOKEN_ELEVATION).cast()),
                    std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                    &mut ret_len,
                )
                .is_ok()
                    && elev.TokenIsElevated != 0;

                if elev_ok {
                    // Exclude SYSTEM (integrity RID >= 0x4000) so OS services don't get user-admin shields.
                    let mut needed = 0u32;
                    let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed);
                    let mut is_system_token = false;
                    if needed > 0 {
                        let mut buf = vec![0u8; needed as usize];
                        if GetTokenInformation(
                            token,
                            TokenIntegrityLevel,
                            Some(buf.as_mut_ptr().cast()),
                            needed,
                            &mut needed,
                        )
                        .is_ok()
                        {
                            let label = &*(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
                            let count_ptr = GetSidSubAuthorityCount(label.Label.Sid);
                            if !count_ptr.is_null() && *count_ptr > 0 {
                                let rid_ptr =
                                    GetSidSubAuthority(label.Label.Sid, (*count_ptr as u32) - 1);
                                if !rid_ptr.is_null() && *rid_ptr >= 0x4000 {
                                    is_system_token = true;
                                }
                            }
                        }
                    }
                    is_elevated_user = !is_system_token;
                }
                let _ = CloseHandle(token);
            }
            let _ = CloseHandle(handle);
            (is_32bit, is_elevated_user)
        }
    }

    #[cfg(not(windows))]
    {
        let _ = pid;
        (false, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_monitor_samples_live_snapshot() {
        let mut monitor = SystemMonitor::new(10);
        monitor.set_persist_history(false);
        monitor.clear_history();
        let snap = monitor.sample();
        assert!(snap.logical_cores >= 1);
        assert!(snap.memory.total_bytes > 0);
        assert!(!snap.processes.is_empty());
        assert_eq!(snap.history.cpu_percent.len(), 1);
    }
}

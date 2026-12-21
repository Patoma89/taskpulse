use std::time::Instant;

use sysinfo::{
    CpuRefreshKind, DiskKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessStatus, ProcessesToUpdate, RefreshKind, System, UpdateKind,
};

use crate::{
    CpuCoreUsage, DiskStats, HistoryBuffer, HistoryPeakPoint, HistoryProcessSnapshot, MemoryStats,
    NetworkStats, ProcessEntry, SystemSnapshot, list_gpus, read_hardware_info, read_perf_counters,
    read_sensors,
};

pub struct SystemMonitor {
    system: System,
    disks: Disks,
    networks: Networks,
    history: HistoryBuffer,
    record_history: bool,
    last_sample: Instant,
    initialized: bool,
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
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        Self {
            system,
            disks,
            networks,
            history: HistoryBuffer::new(history_capacity),
            record_history: true,
            last_sample: Instant::now(),
            initialized: false,
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn set_record_history(&mut self, enabled: bool) {
        self.record_history = enabled;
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
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        self.disks.refresh(true);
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

        let processes: Vec<ProcessEntry> = self
            .system
            .processes()
            .iter()
            .map(|(pid, process)| {
                let disk_usage = process.disk_usage();
                total_disk_read_bytes = total_disk_read_bytes.saturating_add(disk_usage.read_bytes);
                total_disk_write_bytes =
                    total_disk_write_bytes.saturating_add(disk_usage.written_bytes);
                // sysinfo reports unnormalized per-core %; normalize to total system capacity.
                let cpu_percent =
                    (process.cpu_usage() / logical_cores as f32).clamp(0.0, 100.0);
                let name = process.name().to_string_lossy().to_string();
                let memory_bytes = process.memory();

                if cpu_percent > top_cpu_val && !name.eq_ignore_ascii_case("System Idle Process") {
                    top_cpu_val = cpu_percent;
                    top_cpu_name = name.clone();
                }
                if memory_bytes > top_mem_bytes {
                    top_mem_bytes = memory_bytes;
                    top_mem_name = name.clone();
                }

                ProcessEntry {
                    pid: pid.as_u32(),
                    parent_pid: process.parent().map(|p| p.as_u32()),
                    name,
                    exe_path: process
                        .exe()
                        .map(|path| path.to_string_lossy().to_string()),
                    cpu_percent,
                    memory_bytes,
                    disk_read_bytes: disk_usage.read_bytes,
                    disk_write_bytes: disk_usage.written_bytes,
                    status: format_process_status(process.status()),
                    run_time_secs: process.run_time(),
                }
            })
            .collect();

        let total_disk_read_bytes_per_sec = total_disk_read_bytes as f64 / elapsed_secs;
        let total_disk_write_bytes_per_sec = total_disk_write_bytes as f64 / elapsed_secs;
        let total_disk_io_bytes_per_sec =
            total_disk_read_bytes_per_sec + total_disk_write_bytes_per_sec;
        let gpus = list_gpus();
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
                    name: p.name.clone(),
                    exe_path: p.exe_path.clone(),
                    cpu_percent: p.cpu_percent,
                    memory_bytes: p.memory_bytes,
                    disk_bytes_per_sec: p.total_disk_bytes() as f64 / elapsed_secs,
                    status: p.status.clone(),
                })
                .collect();
            let (hms, date_hm) = local_time_strings();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_monitor_samples_live_snapshot() {
        let mut monitor = SystemMonitor::new(10);
        let snap = monitor.sample();
        assert!(snap.logical_cores >= 1);
        assert!(snap.memory.total_bytes > 0);
        assert!(!snap.processes.is_empty());
        assert_eq!(snap.history.cpu_percent.len(), 1);
    }
}

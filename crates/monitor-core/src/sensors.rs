use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CoreCState {
    pub core_index: usize,
    pub c1_percent: f32,
    pub c2_percent: f32,
    pub c3_percent: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SensorReadings {
    pub cpu_temp_c: Option<f32>,
    pub cpu_temp_source: String,
    pub cpu_tjmax_c: Option<f32>,
    pub cpu_core_temps_c: Vec<(usize, f32)>,
    pub cpu_package_power_watts: Option<f32>,
    pub cpu_cores_power_watts: Option<f32>,
    pub cpu_pl1_watts: Option<f32>,
    pub cpu_pl2_watts: Option<f32>,
    pub cpu_core_voltage_v: Option<f32>,
    pub pch_temp_c: Option<f32>,
    pub dram_timings: Option<crate::pawnio::DramTimings>,
    pub pawnio_status: crate::pawnio::PawnIoStatus,
    pub thermal_zones: Vec<(String, f32)>,
    pub cpu_kernel_percent: f32,
    pub cpu_live_freq_mhz: Option<u32>,
    pub cpu_p_core_freq_mhz: Option<u32>,
    pub cpu_e_core_freq_mhz: Option<u32>,
    pub cpu_c1_percent: f32,
    pub cpu_c2_percent: f32,
    pub cpu_c3_percent: f32,
    pub core_c_states: Vec<CoreCState>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_util_percent: Option<u32>,
    pub gpu_mem_util_percent: Option<u32>,
    pub gpu_clock_mhz: Option<u32>,
    pub gpu_mem_clock_mhz: Option<u32>,
    pub gpu_max_clock_mhz: Option<u32>,
    pub gpu_power_watts: Option<f32>,
    pub gpu_power_limit_watts: Option<f32>,
    pub gpu_temp_max_c: Option<u32>,
    pub gpu_fan_percent: Option<u32>,
    pub gpu_driver_version: Option<String>,
    pub gpu_pcie_gen: Option<u32>,
    pub gpu_pcie_width: Option<u32>,
    pub gpu_pcie_tx_kbps: Option<u32>,
    pub gpu_pcie_rx_kbps: Option<u32>,
    pub disk_temp_c: Option<f32>,
    pub disk_warn_temp_c: Option<f32>,
    pub disk_crit_temp_c: Option<f32>,
    pub battery_percent: Option<u8>,
    pub on_ac_power: bool,
}

/// Samples live hardware temperatures, GPU telemetry (NVML), NVMe/SATA disk temperatures,
/// and battery status using clean-room Win32 APIs and public C ABIs.
pub fn read_sensors() -> SensorReadings {
    #[cfg(windows)]
    {
        win_sensors::sample_all()
    }

    #[cfg(not(windows))]
    {
        SensorReadings::default()
    }
}

#[cfg(windows)]
mod win_sensors {
    use std::collections::BTreeMap;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{CloseHandle, FILETIME, HMODULE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{
        IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY,
        STORAGE_TEMPERATURE_DATA_DESCRIPTOR, StorageDeviceTemperatureProperty,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
        PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::Win32::System::Threading::GetSystemTimes;
    use windows::core::{PCSTR, PCWSTR, w};

    use super::{CoreCState, SensorReadings};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct NvmlUtilization {
        gpu: u32,
        memory: u32,
    }

    type NvmlDevice = *mut c_void;
    type FnNvmlInit = unsafe extern "C" fn() -> i32;
    type FnNvmlGetHandle = unsafe extern "C" fn(u32, *mut NvmlDevice) -> i32;
    type FnNvmlGetTemp = unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> i32;
    type FnNvmlGetUtil = unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> i32;
    type FnNvmlGetClock = unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> i32;
    type FnNvmlGetPower = unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32;
    type FnNvmlGetFan = unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32;
    type FnNvmlGetDriverVersion = unsafe extern "C" fn(*mut u8, u32) -> i32;
    type FnNvmlGetPcieThroughput = unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> i32;

    struct NvmlApi {
        _lib: HMODULE,
        get_handle: FnNvmlGetHandle,
        get_temp: FnNvmlGetTemp,
        get_temp_threshold: Option<FnNvmlGetTemp>,
        get_util: FnNvmlGetUtil,
        get_clock: Option<FnNvmlGetClock>,
        get_max_clock: Option<FnNvmlGetClock>,
        get_power: Option<FnNvmlGetPower>,
        get_power_limit: Option<FnNvmlGetPower>,
        get_fan: Option<FnNvmlGetFan>,
        get_pcie_gen: Option<FnNvmlGetPower>,
        get_pcie_width: Option<FnNvmlGetPower>,
        get_pcie_throughput: Option<FnNvmlGetPcieThroughput>,
        driver_version: Option<String>,
    }

    struct WinSensorSampler {
        pdh_query: Option<PDH_HQUERY>,
        pdh_thermal: Option<PDH_HCOUNTER>,
        pdh_high_precision: bool,
        pdh_perf: Option<PDH_HCOUNTER>,
        pdh_c1: Option<PDH_HCOUNTER>,
        pdh_c2: Option<PDH_HCOUNTER>,
        pdh_c3: Option<PDH_HCOUNTER>,
        base_mhz: u32,
        prev_times: Option<(u64, u64, u64)>,
        nvml: Option<NvmlApi>,
        last_disk_temp_at: Option<Instant>,
        cached_disk_temp: (Option<f32>, Option<f32>, Option<f32>),
    }

    // Safety: Win32 PDH query handles and NVML C function pointers are guarded by Mutex.
    unsafe impl Send for WinSensorSampler {}

    impl WinSensorSampler {
        fn init() -> Self {
            let (pdh_query, pdh_thermal, pdh_high_precision, pdh_perf, pdh_c1, pdh_c2, pdh_c3) =
                init_pdh_counters();
            let base_mhz = read_base_mhz();
            let prev_times = read_raw_system_times();
            let nvml = init_nvml();
            Self {
                pdh_query,
                pdh_thermal,
                pdh_high_precision,
                pdh_perf,
                pdh_c1,
                pdh_c2,
                pdh_c3,
                base_mhz,
                prev_times,
                nvml,
                last_disk_temp_at: None,
                cached_disk_temp: (None, None, None),
            }
        }
    }

    static SAMPLER: OnceLock<Mutex<WinSensorSampler>> = OnceLock::new();

    pub fn sample_all() -> SensorReadings {
        let sampler = SAMPLER.get_or_init(|| Mutex::new(WinSensorSampler::init()));
        let mut out = SensorReadings::default();

        if let Ok(mut guard) = sampler.lock() {
            if let Some(q) = guard.pdh_query {
                let collect_ok = unsafe { PdhCollectQueryData(q) == 0 };
                if collect_ok {
                    if let Some(c) = guard.pdh_thermal {
                        let (max_t, zones) = sample_pdh_thermal(c, guard.pdh_high_precision);
                        out.cpu_temp_c = max_t;
                        out.thermal_zones = zones;
                    }
                    if let Some(c) = guard.pdh_perf {
                        let (live, p_freq, e_freq) = sample_pdh_freq(c, guard.base_mhz);
                        out.cpu_live_freq_mhz = live;
                        out.cpu_p_core_freq_mhz = p_freq;
                        out.cpu_e_core_freq_mhz = e_freq;
                    }
                    sample_pdh_cstates(
                        guard.pdh_c1,
                        guard.pdh_c2,
                        guard.pdh_c3,
                        &mut out,
                    );
                }
            }
            out.cpu_kernel_percent = sample_kernel_percent(&mut guard.prev_times);
            if let Some(ref nvml) = guard.nvml {
                sample_nvml(nvml, &mut out);
            }
            let refresh_disk_temp = guard
                .last_disk_temp_at
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
            if refresh_disk_temp {
                let mut w = None;
                let mut c = None;
                let t = sample_disk_temperature(&mut w, &mut c);
                guard.cached_disk_temp = (t, w, c);
                guard.last_disk_temp_at = Some(Instant::now());
            }
            let (dt, dw, dc) = guard.cached_disk_temp;
            out.disk_temp_c = dt;
            out.disk_warn_temp_c = dw;
            out.disk_crit_temp_c = dc;
        }
        let (batt, on_ac) = sample_power_status();
        out.battery_percent = batt;
        out.on_ac_power = on_ac;

        let pawnio = crate::pawnio::sample_pawnio();
        out.pawnio_status = pawnio.status;
        out.cpu_tjmax_c = pawnio.cpu_tjmax_c;
        out.cpu_core_temps_c = pawnio.cpu_core_temps_c;
        out.cpu_package_power_watts = pawnio.cpu_package_power_watts;
        out.cpu_cores_power_watts = pawnio.cpu_cores_power_watts;
        out.cpu_pl1_watts = pawnio.cpu_pl1_watts;
        out.cpu_pl2_watts = pawnio.cpu_pl2_watts;
        out.cpu_core_voltage_v = pawnio.cpu_core_voltage_v;
        out.pch_temp_c = pawnio.pch_temp_c;
        out.dram_timings = pawnio.dram_timings;
        if let Some(pkg_t) = pawnio.cpu_package_temp_c {
            out.cpu_temp_c = Some(pkg_t);
            out.cpu_temp_source = "Sensores del procesador (PawnIO)".to_string();
        } else if out.cpu_temp_c.is_some() {
            out.cpu_temp_source = "Sensores ACPI / Windows PDH".to_string();
        }

        out
    }

    fn read_base_mhz() -> u32 {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
                None,
                KEY_READ,
                &mut hkey,
            )
            .0 != 0
            {
                return 0;
            }
            let mut mhz = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut val_type = REG_VALUE_TYPE::default();
            let res = RegQueryValueExW(
                hkey,
                w!("~MHz"),
                None,
                Some(&mut val_type),
                Some((&mut mhz as *mut u32).cast()),
                Some(&mut size),
            );
            let _ = RegCloseKey(hkey);
            if res.0 == 0 { mhz } else { 0 }
        }
    }

    fn filetime_to_u64(ft: FILETIME) -> u64 {
        (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
    }

    fn read_raw_system_times() -> Option<(u64, u64, u64)> {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
        Some((
            filetime_to_u64(idle),
            filetime_to_u64(kernel),
            filetime_to_u64(user),
        ))
    }

    fn sample_kernel_percent(prev: &mut Option<(u64, u64, u64)>) -> f32 {
        let Some(curr) = read_raw_system_times() else {
            return 0.0;
        };
        let Some(old) = *prev else {
            *prev = Some(curr);
            return 0.0;
        };
        *prev = Some(curr);
        let idle_delta = curr.0.saturating_sub(old.0);
        let kernel_delta = curr.1.saturating_sub(old.1);
        let user_delta = curr.2.saturating_sub(old.2);
        let total = kernel_delta.saturating_add(user_delta);
        if total == 0 {
            return 0.0;
        }
        let kernel_only = kernel_delta.saturating_sub(idle_delta);
        ((kernel_only as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    }

    fn add_pdh_counter(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut counter = PDH_HCOUNTER::default();
        let status = unsafe { PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter) };
        (status == 0).then_some(counter)
    }

    #[allow(clippy::type_complexity)]
    fn init_pdh_counters() -> (
        Option<PDH_HQUERY>,
        Option<PDH_HCOUNTER>,
        bool,
        Option<PDH_HCOUNTER>,
        Option<PDH_HCOUNTER>,
        Option<PDH_HCOUNTER>,
        Option<PDH_HCOUNTER>,
    ) {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return (None, None, false, None, None, None, None);
            }

            let (thermal, high_prec) = if let Some(c) =
                add_pdh_counter(query, r"\Thermal Zone Information(*)\High Precision Temperature")
            {
                (Some(c), true)
            } else if let Some(c) =
                add_pdh_counter(query, r"\Thermal Zone Information(*)\Temperature")
            {
                (Some(c), false)
            } else {
                (None, false)
            };

            let perf = add_pdh_counter(query, r"\Processor Information(*)\% Processor Performance");
            let c1 = add_pdh_counter(query, r"\Processor Information(*)\% C1 Time");
            let c2 = add_pdh_counter(query, r"\Processor Information(*)\% C2 Time");
            let c3 = add_pdh_counter(query, r"\Processor Information(*)\% C3 Time");

            let _ = PdhCollectQueryData(query);
            (Some(query), thermal, high_prec, perf, c1, c2, c3)
        }
    }

    fn read_pdh_array(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        unsafe {
            let mut buf_size = 0u32;
            let mut item_count = 0u32;
            let _ = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                None,
            );
            if buf_size == 0 || item_count == 0 {
                return Vec::new();
            }

            let mut buf = vec![0u8; buf_size as usize];
            let res = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                Some(buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>()),
            );
            if res != 0 {
                return Vec::new();
            }

            let items = std::slice::from_raw_parts(
                buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                item_count as usize,
            );
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                if item.FmtValue.CStatus != 0 {
                    continue;
                }
                let name = read_pwstr(item.szName.0);
                out.push((name, item.FmtValue.Anonymous.doubleValue));
            }
            out
        }
    }

    fn read_pwstr(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *ptr.add(len) != 0 && len < 260 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
                .trim()
                .to_string()
        }
    }

    fn sample_pdh_thermal(counter: PDH_HCOUNTER, high_prec: bool) -> (Option<f32>, Vec<(String, f32)>) {
        let mut best: Option<f32> = None;
        let mut zones = Vec::new();
        for (name, raw) in read_pdh_array(counter) {
            let celsius = if high_prec || raw > 1000.0 {
                (raw / 10.0 - 273.15) as f32
            } else if raw > 200.0 {
                (raw - 273.15) as f32
            } else {
                raw as f32
            };
            if (15.0..=115.0).contains(&celsius) {
                best = Some(best.map_or(celsius, |cur| cur.max(celsius)));
                zones.push((name, celsius));
            }
        }
        (best, zones)
    }

    fn parse_logical_core_index(instance: &str) -> Option<usize> {
        if instance.contains("_Total") {
            return None;
        }
        let tail = instance.rsplit(',').next().unwrap_or(instance);
        tail.trim().parse::<usize>().ok()
    }

    fn sample_pdh_freq(
        counter: PDH_HCOUNTER,
        base_mhz: u32,
    ) -> (Option<u32>, Option<u32>, Option<u32>) {
        if base_mhz == 0 {
            return (None, None, None);
        }
        let hw = crate::hardware::read_hardware_info();
        let is_hybrid = hw.cpu.p_cores > 0 && hw.cpu.e_cores > 0 && !hw.cpu.logical_is_p_core.is_empty();
        let mut total_freq: Option<u32> = None;
        let mut p_sum = 0.0f64;
        let mut p_cnt = 0u32;
        let mut e_sum = 0.0f64;
        let mut e_cnt = 0u32;

        for (name, pct) in read_pdh_array(counter) {
            let mhz = (f64::from(base_mhz) * (pct / 100.0)).round();
            if !(100.0..=9000.0).contains(&mhz) {
                continue;
            }
            if name == "_Total" {
                total_freq = Some(mhz as u32);
            } else if is_hybrid && let Some(core_ix) = parse_logical_core_index(&name) {
                if hw.cpu.logical_is_p_core.get(core_ix).copied().unwrap_or(false) {
                    p_sum += mhz;
                    p_cnt += 1;
                } else {
                    e_sum += mhz;
                    e_cnt += 1;
                }
            }
        }

        let p_avg = (p_cnt > 0).then(|| (p_sum / f64::from(p_cnt)).round() as u32);
        let e_avg = (e_cnt > 0).then(|| (e_sum / f64::from(e_cnt)).round() as u32);
        (total_freq, p_avg, e_avg)
    }

    fn sample_pdh_cstates(
        c1: Option<PDH_HCOUNTER>,
        c2: Option<PDH_HCOUNTER>,
        c3: Option<PDH_HCOUNTER>,
        out: &mut SensorReadings,
    ) {
        let mut per_core: BTreeMap<usize, [f32; 3]> = BTreeMap::new();
        for (slot_ix, maybe_c) in [(0usize, c1), (1usize, c2), (2usize, c3)] {
            let Some(counter) = maybe_c else {
                continue;
            };
            for (name, raw) in read_pdh_array(counter) {
                let val = (raw as f32).clamp(0.0, 100.0);
                if name == "_Total" {
                    match slot_ix {
                        0 => out.cpu_c1_percent = val,
                        1 => out.cpu_c2_percent = val,
                        _ => out.cpu_c3_percent = val,
                    }
                } else if let Some(core_ix) = parse_logical_core_index(&name) {
                    per_core.entry(core_ix).or_insert([0.0; 3])[slot_ix] = val;
                }
            }
        }
        out.core_c_states = per_core
            .into_iter()
            .map(|(core_index, arr)| CoreCState {
                core_index,
                c1_percent: arr[0],
                c2_percent: arr[1],
                c3_percent: arr[2],
            })
            .collect();
    }

    fn load_proc<T>(module: HMODULE, name: &[u8]) -> Option<T> {
        unsafe {
            let proc_addr = GetProcAddress(module, PCSTR(name.as_ptr()))?;
            Some(std::mem::transmute_copy(&proc_addr))
        }
    }

    fn init_nvml() -> Option<NvmlApi> {
        let candidates = [
            "nvml.dll",
            r"C:\Windows\System32\nvml.dll",
            r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll",
        ];

        unsafe {
            let mut lib: Option<HMODULE> = None;
            for path in candidates {
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                if let Ok(h) = LoadLibraryW(PCWSTR(wide.as_ptr())) {
                    lib = Some(h);
                    break;
                }
            }
            let lib = lib?;
            let init_fn: FnNvmlInit = load_proc(lib, b"nvmlInit_v2\0")?;
            if init_fn() != 0 {
                return None;
            }
            let get_handle: FnNvmlGetHandle = load_proc(lib, b"nvmlDeviceGetHandleByIndex_v2\0")?;
            let get_temp: FnNvmlGetTemp = load_proc(lib, b"nvmlDeviceGetTemperature\0")?;
            let get_temp_threshold: Option<FnNvmlGetTemp> =
                load_proc(lib, b"nvmlDeviceGetTemperatureThreshold\0");
            let get_util: FnNvmlGetUtil = load_proc(lib, b"nvmlDeviceGetUtilizationRates\0")?;
            let get_clock: Option<FnNvmlGetClock> = load_proc(lib, b"nvmlDeviceGetClockInfo\0");
            let get_max_clock: Option<FnNvmlGetClock> =
                load_proc(lib, b"nvmlDeviceGetMaxClockInfo\0");
            let get_power: Option<FnNvmlGetPower> = load_proc(lib, b"nvmlDeviceGetPowerUsage\0");
            let get_power_limit: Option<FnNvmlGetPower> =
                load_proc(lib, b"nvmlDeviceGetPowerManagementLimit\0");
            let get_fan: Option<FnNvmlGetFan> = load_proc(lib, b"nvmlDeviceGetFanSpeed\0");
            let get_pcie_gen: Option<FnNvmlGetPower> =
                load_proc(lib, b"nvmlDeviceGetCurrPcieLinkGeneration\0");
            let get_pcie_width: Option<FnNvmlGetPower> =
                load_proc(lib, b"nvmlDeviceGetCurrPcieLinkWidth\0");
            let get_pcie_throughput: Option<FnNvmlGetPcieThroughput> =
                load_proc(lib, b"nvmlDeviceGetPcieThroughput\0");
            let get_drv: Option<FnNvmlGetDriverVersion> =
                load_proc(lib, b"nvmlSystemGetDriverVersion\0");
            let driver_version = get_drv.and_then(|f| {
                let mut buf = [0u8; 80];
                if f(buf.as_mut_ptr(), buf.len() as u32) == 0 {
                    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
                    (!s.is_empty()).then_some(s)
                } else {
                    None
                }
            });

            Some(NvmlApi {
                _lib: lib,
                get_handle,
                get_temp,
                get_temp_threshold,
                get_util,
                get_clock,
                get_max_clock,
                get_power,
                get_power_limit,
                get_fan,
                get_pcie_gen,
                get_pcie_width,
                get_pcie_throughput,
                driver_version,
            })
        }
    }

    fn sample_nvml(api: &NvmlApi, out: &mut SensorReadings) {
        out.gpu_driver_version = api.driver_version.clone();
        unsafe {
            let mut device: NvmlDevice = std::ptr::null_mut();
            if (api.get_handle)(0, &mut device) != 0 || device.is_null() {
                return;
            }
            let mut temp = 0u32;
            // NVML_TEMPERATURE_GPU = 0
            if (api.get_temp)(device, 0, &mut temp) == 0 && (10..=115).contains(&temp) {
                out.gpu_temp_c = Some(temp as f32);
            }
            if let Some(thresh_fn) = api.get_temp_threshold {
                let mut max_t = 0u32;
                // NVML_TEMPERATURE_THRESHOLD_SHUTDOWN = 0
                if thresh_fn(device, 0, &mut max_t) == 0 && (40..=130).contains(&max_t) {
                    out.gpu_temp_max_c = Some(max_t);
                }
            }
            let mut util = NvmlUtilization::default();
            if (api.get_util)(device, &mut util) == 0 {
                out.gpu_util_percent = Some(util.gpu.min(100));
                out.gpu_mem_util_percent = Some(util.memory.min(100));
            }
            // NVML_CLOCK_GRAPHICS = 0, NVML_CLOCK_MEM = 2
            if let Some(clock_fn) = api.get_clock {
                let mut mhz = 0u32;
                if clock_fn(device, 0, &mut mhz) == 0 && mhz > 0 {
                    out.gpu_clock_mhz = Some(mhz);
                }
                let mut mem_mhz = 0u32;
                if clock_fn(device, 2, &mut mem_mhz) == 0 && mem_mhz > 0 {
                    out.gpu_mem_clock_mhz = Some(mem_mhz);
                }
            }
            if let Some(max_clock_fn) = api.get_max_clock {
                let mut mhz = 0u32;
                if max_clock_fn(device, 0, &mut mhz) == 0 && mhz > 0 {
                    out.gpu_max_clock_mhz = Some(mhz);
                }
            }
            if let Some(power_fn) = api.get_power {
                let mut mw = 0u32;
                if power_fn(device, &mut mw) == 0 {
                    out.gpu_power_watts = Some(mw as f32 / 1000.0);
                }
            }
            if let Some(limit_fn) = api.get_power_limit {
                let mut mw = 0u32;
                if limit_fn(device, &mut mw) == 0 && mw > 0 {
                    out.gpu_power_limit_watts = Some(mw as f32 / 1000.0);
                }
            }
            if let Some(fan_fn) = api.get_fan {
                let mut fan_pct = 0u32;
                if fan_fn(device, &mut fan_pct) == 0 && fan_pct <= 100 {
                    out.gpu_fan_percent = Some(fan_pct);
                }
            }
            if let Some(pcie_gen_fn) = api.get_pcie_gen {
                let mut pcie_gen = 0u32;
                if pcie_gen_fn(device, &mut pcie_gen) == 0 && (1..=6).contains(&pcie_gen) {
                    out.gpu_pcie_gen = Some(pcie_gen);
                }
            }
            if let Some(pcie_width_fn) = api.get_pcie_width {
                let mut width = 0u32;
                if pcie_width_fn(device, &mut width) == 0 && (1..=32).contains(&width) {
                    out.gpu_pcie_width = Some(width);
                }
            }
            if let Some(pcie_tp_fn) = api.get_pcie_throughput {
                let mut tx = 0u32;
                let mut rx = 0u32;
                // NVML_PCIE_UTIL_TX_BYTES = 0, NVML_PCIE_UTIL_RX_BYTES = 1 (KB/s)
                if pcie_tp_fn(device, 0, &mut tx) == 0 {
                    out.gpu_pcie_tx_kbps = Some(tx);
                }
                if pcie_tp_fn(device, 1, &mut rx) == 0 {
                    out.gpu_pcie_rx_kbps = Some(rx);
                }
            }
        }
    }

    fn sample_disk_temperature(
        warn_out: &mut Option<f32>,
        crit_out: &mut Option<f32>,
    ) -> Option<f32> {
        let mut best: Option<f32> = None;
        for idx in 0..4 {
            let path = format!(r"\\.\PhysicalDrive{idx}");
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let Ok(handle) = CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                ) else {
                    continue;
                };

                let query = STORAGE_PROPERTY_QUERY {
                    PropertyId: StorageDeviceTemperatureProperty,
                    QueryType: PropertyStandardQuery,
                    ..Default::default()
                };
                let mut desc = STORAGE_TEMPERATURE_DATA_DESCRIPTOR::default();
                let mut bytes_returned = 0u32;
                let ok = DeviceIoControl(
                    handle,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    Some((&query as *const STORAGE_PROPERTY_QUERY).cast()),
                    std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                    Some((&mut desc as *mut STORAGE_TEMPERATURE_DATA_DESCRIPTOR).cast()),
                    std::mem::size_of::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>() as u32,
                    Some(&mut bytes_returned),
                    None,
                )
                .is_ok();
                let _ = CloseHandle(handle);

                if ok && desc.InfoCount > 0 {
                    let temp_info = desc.TemperatureInfo[0];
                    let temp_c = temp_info.Temperature as f32;
                    if (15.0..=95.0).contains(&temp_c) {
                        best = Some(best.map_or(temp_c, |cur| cur.max(temp_c)));
                    }
                    let warn = desc.WarningTemperature as f32;
                    if (30.0..=125.0).contains(&warn) && warn_out.is_none() {
                        *warn_out = Some(warn);
                    }
                    let crit = desc.CriticalTemperature as f32;
                    if (35.0..=135.0).contains(&crit) && crit_out.is_none() {
                        *crit_out = Some(crit);
                    }
                }
            }
        }
        best
    }

    fn sample_power_status() -> (Option<u8>, bool) {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
            return (None, true);
        }
        let has_battery = (status.BatteryFlag & 128) == 0 && status.BatteryLifePercent <= 100;
        let on_ac = status.ACLineStatus == 1;
        (has_battery.then_some(status.BatteryLifePercent), on_ac)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_sensors_runs_cleanly() {
        let readings = read_sensors();
        if let Some(t) = readings.cpu_temp_c {
            assert!((10.0..=120.0).contains(&t));
        }
        if let Some(t) = readings.disk_temp_c {
            assert!((10.0..=100.0).contains(&t));
        }
    }
}

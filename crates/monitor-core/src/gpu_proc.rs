use std::collections::HashMap;

/// Parses the PID integer from a Windows GPU Engine PDH instance name,
/// e.g. `pid_1234_luid_0x00000000_0x0000abcd_phys_0_eng_0_engtype_3D`.
pub fn parse_pid_from_gpu_instance_name(instance: &str) -> Option<u32> {
    let rest = instance.strip_prefix("pid_")?;
    let digits_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    if digits_end == 0 {
        return None;
    }
    rest[..digits_end].parse::<u32>().ok()
}

pub use imp::PerProcessGpuCollector;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };
    use windows::core::{PCWSTR, w};

    const PDH_MORE_DATA: u32 = 0x8000_07D2;

    /// Clean-room PDH collector for per-process GPU engine utilization (`\\GPU Engine(*)\\Utilization Percentage`).
    pub struct PerProcessGpuCollector {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        primed: bool,
        last_map: HashMap<u32, f32>,
    }

    unsafe impl Send for PerProcessGpuCollector {}

    impl Default for PerProcessGpuCollector {
        fn default() -> Self {
            Self::new()
        }
    }

    impl PerProcessGpuCollector {
        pub fn new() -> Self {
            unsafe {
                let mut query = PDH_HQUERY::default();
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                    return Self {
                        query: PDH_HQUERY::default(),
                        counter: PDH_HCOUNTER::default(),
                        primed: false,
                        last_map: HashMap::new(),
                    };
                }
                let mut counter = PDH_HCOUNTER::default();
                if PdhAddEnglishCounterW(
                    query,
                    w!("\\GPU Engine(*)\\Utilization Percentage"),
                    0,
                    &mut counter,
                ) != 0
                {
                    let _ = PdhCloseQuery(query);
                    return Self {
                        query: PDH_HQUERY::default(),
                        counter: PDH_HCOUNTER::default(),
                        primed: false,
                        last_map: HashMap::new(),
                    };
                }
                let _ = PdhCollectQueryData(query);
                Self {
                    query,
                    counter,
                    primed: true,
                    last_map: HashMap::new(),
                }
            }
        }

        pub fn cached(&self) -> &HashMap<u32, f32> {
            &self.last_map
        }

        pub fn sample(&mut self) -> &HashMap<u32, f32> {
            if self.query.is_invalid() || self.counter.is_invalid() {
                return &self.last_map;
            }
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return &self.last_map;
                }
                if !self.primed {
                    self.primed = true;
                    return &self.last_map;
                }

                let mut buf_size: u32 = 0;
                let mut item_count: u32 = 0;
                let status = PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut buf_size,
                    &mut item_count,
                    None,
                );
                if status != PDH_MORE_DATA || buf_size == 0 {
                    return &self.last_map;
                }

                // Allocate aligned storage for PDH_FMT_COUNTERVALUE_ITEM_W array.
                let item_size = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>().max(1);
                let align_cap = (buf_size as usize).div_ceil(item_size) + 1;
                let mut storage: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> =
                    vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); align_cap];
                let mut real_bytes = (storage.len() * item_size) as u32;

                let status2 = PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut real_bytes,
                    &mut item_count,
                    Some(storage.as_mut_ptr()),
                );
                if status2 != 0 {
                    return &self.last_map;
                }

                let mut totals: HashMap<u32, f64> = HashMap::new();
                for item in storage.iter().take(item_count as usize) {
                    if item.szName.is_null() {
                        continue;
                    }
                    let name = read_pwstr(item.szName.0);
                    if let Some(pid) = parse_pid_from_gpu_instance_name(&name) {
                        let val = item.FmtValue.Anonymous.doubleValue;
                        if val.is_finite() && val > 0.0 {
                            *totals.entry(pid).or_insert(0.0) += val;
                        }
                    }
                }
                let _ = c_void::from; // keep import tidy if unused check not needed
                self.last_map = totals
                    .into_iter()
                    .map(|(pid, v)| (pid, (v as f32).clamp(0.0, 100.0)))
                    .collect();
                &self.last_map
            }
        }
    }

    impl Drop for PerProcessGpuCollector {
        fn drop(&mut self) {
            unsafe {
                if !self.query.is_invalid() {
                    let _ = PdhCloseQuery(self.query);
                }
            }
        }
    }

    unsafe fn read_pwstr(ptr: *const u16) -> String {
        unsafe {
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 512 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            String::from_utf16_lossy(slice)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PerProcessGpuCollector {
        last_map: HashMap<u32, f32>,
    }

    impl PerProcessGpuCollector {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn cached(&self) -> &HashMap<u32, f32> {
            &self.last_map
        }

        pub fn sample(&mut self) -> &HashMap<u32, f32> {
            &self.last_map
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pid_from_gpu_instance_name_extracts_pid() {
        assert_eq!(
            parse_pid_from_gpu_instance_name(
                "pid_1234_luid_0x00000000_0x0000abcd_phys_0_eng_0_engtype_3D"
            ),
            Some(1234)
        );
        assert_eq!(parse_pid_from_gpu_instance_name("pid_4_luid_0x0"), Some(4));
        assert_eq!(parse_pid_from_gpu_instance_name("invalid_123"), None);
        assert_eq!(parse_pid_from_gpu_instance_name("pid_abc"), None);
    }
}

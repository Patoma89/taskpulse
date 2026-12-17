use serde::{Deserialize, Serialize};

/// System-wide performance counters reported by Windows `GetPerformanceInfo`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemPerfCounters {
    pub process_count: u32,
    pub thread_count: u32,
    pub handle_count: u32,
    pub system_cache_bytes: u64,
    pub kernel_paged_bytes: u64,
    pub kernel_nonpaged_bytes: u64,
    pub commit_total_bytes: u64,
    pub commit_limit_bytes: u64,
}

/// Reads live process/thread/handle counts and kernel memory totals.
pub fn read_perf_counters() -> SystemPerfCounters {
    #[cfg(windows)]
    {
        read_windows_perf_counters()
    }

    #[cfg(not(windows))]
    {
        SystemPerfCounters::default()
    }
}

#[cfg(windows)]
fn read_windows_perf_counters() -> SystemPerfCounters {
    use std::mem::size_of;
    use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};

    let mut info = PERFORMANCE_INFORMATION {
        cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };

    let ok = unsafe { GetPerformanceInfo(&mut info, info.cb) }.is_ok();
    if !ok {
        return SystemPerfCounters::default();
    }

    let page_size = info.PageSize as u64;
    SystemPerfCounters {
        process_count: info.ProcessCount,
        thread_count: info.ThreadCount,
        handle_count: info.HandleCount,
        system_cache_bytes: (info.SystemCache as u64).saturating_mul(page_size),
        kernel_paged_bytes: (info.KernelPaged as u64).saturating_mul(page_size),
        kernel_nonpaged_bytes: (info.KernelNonpaged as u64).saturating_mul(page_size),
        commit_total_bytes: (info.CommitTotal as u64).saturating_mul(page_size),
        commit_limit_bytes: (info.CommitLimit as u64).saturating_mul(page_size),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_perf_counters_returns_valid_struct() {
        let counters = read_perf_counters();
        #[cfg(windows)]
        {
            assert!(counters.process_count > 0);
            assert!(counters.thread_count > 0);
            assert!(counters.handle_count > 0);
        }
        let _ = counters;
    }
}

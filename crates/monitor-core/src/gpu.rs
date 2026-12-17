use serde::{Deserialize, Serialize};

/// Telemetry snapshot for a hardware GPU adapter discovered via DXGI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuStats {
    pub name: String,
    pub vendor: String,
    pub dedicated_vram_bytes: u64,
    pub shared_memory_bytes: u64,
    pub vram_used_bytes: u64,
    pub vram_budget_bytes: u64,
}

impl GpuStats {
    /// Returns dedicated VRAM utilization percentage in `0.0..=100.0`.
    pub fn vram_usage_percent(&self) -> f32 {
        let denom = self.dedicated_vram_bytes.max(self.vram_budget_bytes);
        if denom == 0 {
            0.0
        } else {
            ((self.vram_used_bytes as f64 / denom as f64) * 100.0).clamp(0.0, 100.0) as f32
        }
    }
}

/// Enumerates hardware GPU adapters and live local VRAM usage via DXGI on Windows.
pub fn list_gpus() -> Vec<GpuStats> {
    #[cfg(windows)]
    {
        query_dxgi_gpus()
    }

    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
fn query_dxgi_gpus() -> Vec<GpuStats> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
        DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory1,
    };
    use windows::core::Interface;

    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };

    let mut result = Vec::new();
    let mut index = 0u32;

    loop {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        index += 1;

        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };

        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
            continue;
        }

        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end])
            .trim()
            .to_string();

        let vendor = match desc.VendorId {
            0x10DE => "NVIDIA".to_string(),
            0x1002 => "AMD".to_string(),
            0x8086 => "Intel".to_string(),
            other => format!("0x{other:04X}"),
        };

        let mut vram_used_bytes = 0u64;
        let mut vram_budget_bytes = desc.DedicatedVideoMemory as u64;
        if let Ok(adapter3) = adapter.cast::<IDXGIAdapter3>() {
            let mut mem_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            if unsafe {
                adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut mem_info)
            }
            .is_ok()
            {
                vram_used_bytes = mem_info.CurrentUsage;
                if mem_info.Budget > 0 {
                    vram_budget_bytes = mem_info.Budget;
                }
            }
        }

        result.push(GpuStats {
            name: if name.is_empty() {
                "GPU".to_string()
            } else {
                name
            },
            vendor,
            dedicated_vram_bytes: desc.DedicatedVideoMemory as u64,
            shared_memory_bytes: desc.SharedSystemMemory as u64,
            vram_used_bytes,
            vram_budget_bytes,
        });
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_gpus_runs_without_panicking() {
        let gpus = list_gpus();
        for gpu in gpus {
            assert!(!gpu.name.is_empty());
            assert!((0.0..=100.0).contains(&gpu.vram_usage_percent()));
        }
    }
}

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CpuHardwareInfo {
    pub vendor: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub microcode_revision: Option<u32>,
    pub sockets: u32,
    pub p_cores: usize,
    pub e_cores: usize,
    pub logical_is_p_core: Vec<bool>,
    pub virtualization_enabled: bool,
    pub l1_cache_bytes: u64,
    pub l2_cache_bytes: u64,
    pub l3_cache_bytes: u64,
    pub instruction_sets: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemorySlotInfo {
    pub locator: String,
    pub manufacturer: String,
    pub part_number: String,
    pub capacity_bytes: u64,
    pub speed_mts: u32,
    pub configured_speed_mts: u32,
    pub ranks: u8,
    pub data_width_bits: u16,
    pub total_width_bits: u16,
    pub voltage_mv: u16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryHardwareInfo {
    pub total_slots: usize,
    pub used_slots: usize,
    pub memory_type: String,
    pub form_factor: String,
    pub configured_speed_mts: u32,
    pub total_installed_bytes: u64,
    pub slots: Vec<MemorySlotInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageHardwareInfo {
    pub model: String,
    pub firmware: String,
    pub serial: String,
    pub bus_type: String,
    pub capacity_bytes: u64,
    pub logical_sector_bytes: u32,
    pub physical_sector_bytes: u32,
    pub trim_enabled: bool,
    pub write_cache_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NvmeSmartInfo {
    pub drive_index: u32,
    pub read_time_hms: String,
    pub critical_warning: u8,
    pub composite_temp_k: u16,
    pub available_spare: u8,
    pub available_spare_threshold: u8,
    pub percentage_used: u8,
    pub data_units_read: u128,
    pub data_units_written: u128,
    pub host_read_commands: u128,
    pub host_write_commands: u128,
    pub controller_busy_time_mins: u128,
    pub power_cycles: u128,
    pub power_on_hours: u128,
    pub unsafe_shutdowns: u128,
    pub media_errors: u128,
    pub num_err_log_entries: u128,
    pub warning_temp_time_mins: u32,
    pub critical_temp_time_mins: u32,
    pub temp_sensors_k: [u16; 8],
    pub thermal_mgmt_t1_transitions: u32,
    pub thermal_mgmt_t2_transitions: u32,
    pub thermal_mgmt_t1_total_secs: u32,
    pub thermal_mgmt_t2_total_secs: u32,
}

impl NvmeSmartInfo {
    pub fn life_remaining_percent(&self) -> u8 {
        100u8.saturating_sub(self.percentage_used.min(100))
    }

    pub fn composite_temp_c(&self) -> Option<f32> {
        kelvin_to_celsius(self.composite_temp_k)
    }

    pub fn sensor_temp_c(&self, idx: usize) -> Option<f32> {
        self.temp_sensors_k.get(idx).copied().and_then(kelvin_to_celsius)
    }

    pub fn total_bytes_read(&self) -> u64 {
        (self.data_units_read.saturating_mul(512_000)).min(u64::MAX as u128) as u64
    }

    pub fn total_bytes_written(&self) -> u64 {
        (self.data_units_written.saturating_mul(512_000)).min(u64::MAX as u128) as u64
    }
}

fn kelvin_to_celsius(k: u16) -> Option<f32> {
    if k == 0 {
        return None;
    }
    let c = f32::from(k) - 273.15;
    (-40.0..=150.0).contains(&c).then_some(c)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetworkAdapterInfo {
    pub friendly_name: String,
    pub description: String,
    pub connection_type: String,
    pub link_speed_bps: u64,
    pub ipv4_addrs: Vec<String>,
    pub ipv6_addrs: Vec<String>,
    pub mac_address: String,
    pub is_up: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub cpu: CpuHardwareInfo,
    pub memory: MemoryHardwareInfo,
    pub storage: Option<StorageHardwareInfo>,
    pub network_adapters: Vec<NetworkAdapterInfo>,
}

static CACHED_HW: OnceLock<HardwareInfo> = OnceLock::new();

/// Reads static/firmware hardware details once per process using clean-room Win32 & CPUID APIs.
pub fn read_hardware_info() -> HardwareInfo {
    CACHED_HW.get_or_init(probe_hardware_info).clone()
}

/// Queries live NVMe SMART/Health Information Log Page (`0x02`) on physical drives.
pub fn read_nvme_smart() -> Option<NvmeSmartInfo> {
    #[cfg(windows)]
    {
        win_hw::probe_nvme_smart()
    }

    #[cfg(not(windows))]
    {
        None
    }
}

fn probe_hardware_info() -> HardwareInfo {
    #[cfg(windows)]
    {
        win_hw::probe_all()
    }

    #[cfg(not(windows))]
    {
        HardwareInfo::default()
    }
}

#[cfg(windows)]
mod win_hw {
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER};
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_PREFIX, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{
        DEVICE_TRIM_DESCRIPTOR, DISK_GEOMETRY_EX, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
        IOCTL_STORAGE_QUERY_PROPERTY, NVMeDataTypeLogPage, PropertyStandardQuery, ProtocolTypeNvme,
        STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_ID,
        STORAGE_PROPERTY_QUERY, STORAGE_PROTOCOL_DATA_DESCRIPTOR, STORAGE_PROTOCOL_SPECIFIC_DATA,
        STORAGE_WRITE_CACHE_PROPERTY, StorageAccessAlignmentProperty,
        StorageAdapterProtocolSpecificProperty, StorageDeviceProperty, StorageDeviceTrimProperty,
        StorageDeviceWriteCacheProperty,
    };
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::Win32::System::SystemInformation::{
        GetLocalTime, GetLogicalProcessorInformationEx, GetSystemFirmwareTable,
        LOGICAL_PROCESSOR_RELATIONSHIP, RSMB, RelationCache, RelationProcessorCore,
        RelationProcessorPackage, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
    use windows::core::{PCWSTR, w};

    pub fn probe_all() -> HardwareInfo {
        HardwareInfo {
            cpu: probe_cpu_hw(),
            memory: probe_smbios_memory(),
            storage: probe_primary_storage(),
            network_adapters: probe_network_adapters(),
        }
    }

    fn probe_cpu_hw() -> CpuHardwareInfo {
        let mut info = CpuHardwareInfo::default();

        #[cfg(target_arch = "x86_64")]
        {
            use core::arch::x86_64::{__cpuid, __cpuid_count};
            let leaf0 = __cpuid(0);
            let mut vendor_bytes = [0u8; 12];
            vendor_bytes[0..4].copy_from_slice(&leaf0.ebx.to_le_bytes());
            vendor_bytes[4..8].copy_from_slice(&leaf0.edx.to_le_bytes());
            vendor_bytes[8..12].copy_from_slice(&leaf0.ecx.to_le_bytes());
            info.vendor = String::from_utf8_lossy(&vendor_bytes).trim().to_string();

            let max_leaf = leaf0.eax;
            if max_leaf >= 1 {
                let leaf1 = __cpuid(1);
                let base_family = (leaf1.eax >> 8) & 0xF;
                let ext_family = (leaf1.eax >> 20) & 0xFF;
                info.family = if base_family == 0xF {
                    base_family + ext_family
                } else {
                    base_family
                };
                let base_model = (leaf1.eax >> 4) & 0xF;
                let ext_model = (leaf1.eax >> 16) & 0xF;
                info.model = if base_family == 0x6 || base_family == 0xF {
                    (ext_model << 4) | base_model
                } else {
                    base_model
                };
                info.stepping = leaf1.eax & 0xF;

                let mut sets = Vec::new();
                let edx = leaf1.edx;
                let ecx = leaf1.ecx;
                if (edx & (1 << 25)) != 0 {
                    sets.push("SSE".to_string());
                }
                if (edx & (1 << 26)) != 0 {
                    sets.push("SSE2".to_string());
                }
                if (ecx & (1 << 0)) != 0 {
                    sets.push("SSE3".to_string());
                }
                if (ecx & (1 << 9)) != 0 {
                    sets.push("SSSE3".to_string());
                }
                if (ecx & (1 << 19)) != 0 {
                    sets.push("SSE4.1".to_string());
                }
                if (ecx & (1 << 20)) != 0 {
                    sets.push("SSE4.2".to_string());
                }
                if (ecx & (1 << 28)) != 0 {
                    sets.push("AVX".to_string());
                }
                if (ecx & (1 << 12)) != 0 {
                    sets.push("FMA".to_string());
                }
                if (ecx & (1 << 25)) != 0 {
                    sets.push("AES".to_string());
                }
                if (ecx & (1 << 23)) != 0 {
                    sets.push("POPCNT".to_string());
                }
                if (ecx & (1 << 1)) != 0 {
                    sets.push("PCLMULQDQ".to_string());
                }
                if (ecx & (1 << 29)) != 0 {
                    sets.push("F16C".to_string());
                }

                if max_leaf >= 7 {
                    let leaf7 = __cpuid_count(7, 0);
                    if (leaf7.ebx & (1 << 5)) != 0 {
                        sets.push("AVX2".to_string());
                    }
                    if (leaf7.ebx & (1 << 3)) != 0 {
                        sets.push("BMI1".to_string());
                    }
                    if (leaf7.ebx & (1 << 8)) != 0 {
                        sets.push("BMI2".to_string());
                    }
                    if (leaf7.ebx & (1 << 19)) != 0 {
                        sets.push("ADX".to_string());
                    }
                    if (leaf7.ebx & (1 << 29)) != 0 {
                        sets.push("SHA".to_string());
                    }
                    if (leaf7.ecx & (1 << 9)) != 0 {
                        sets.push("VAES".to_string());
                    }
                    if (leaf7.ecx & (1 << 10)) != 0 {
                        sets.push("VPCLMULQDQ".to_string());
                    }
                    if (leaf7.ebx & (1 << 16)) != 0 {
                        sets.push("AVX-512F".to_string());
                    }
                    if leaf7.eax >= 1 {
                        let leaf7_1 = __cpuid_count(7, 1);
                        if (leaf7_1.eax & (1 << 4)) != 0 {
                            sets.push("AVX-VNNI".to_string());
                        }
                    }
                }

                let ext0 = __cpuid(0x8000_0000);
                if ext0.eax >= 0x8000_0001 {
                    let ext1 = __cpuid(0x8000_0001);
                    if (ext1.ecx & (1 << 5)) != 0 {
                        sets.push("LZCNT".to_string());
                    }
                    if info.vendor.contains("AMD") && (ext1.ecx & (1 << 2)) != 0 {
                        info.virtualization_enabled = true;
                    }
                }
                if !info.virtualization_enabled && ((ecx & (1 << 5)) != 0 || (ecx & (1 << 31)) != 0)
                {
                    info.virtualization_enabled = true;
                }
                info.instruction_sets = sets;
            }
        }

        if unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) }.as_bool() {
            info.virtualization_enabled = true;
        }

        info.microcode_revision = read_microcode_revision();
        let (sockets, l1, l2, l3, p_cores, e_cores, logical_is_p_core) = probe_topology_and_cache();
        info.sockets = sockets.max(1);
        info.l1_cache_bytes = l1;
        info.l2_cache_bytes = l2;
        info.l3_cache_bytes = l3;
        info.p_cores = p_cores;
        info.e_cores = e_cores;
        info.logical_is_p_core = logical_is_p_core;
        info
    }

    fn read_microcode_revision() -> Option<u32> {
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
                return None;
            }
            let mut buf = [0u8; 16];
            let mut size = buf.len() as u32;
            let mut val_type = REG_VALUE_TYPE::default();
            let res = RegQueryValueExW(
                hkey,
                w!("Update Revision"),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            );
            let _ = RegCloseKey(hkey);
            if res.0 != 0 || size < 4 {
                return None;
            }
            if size >= 8 {
                let hi = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
                if hi != 0 {
                    return Some(hi);
                }
            }
            Some(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
        }
    }

    fn query_proc_info(rel: LOGICAL_PROCESSOR_RELATIONSHIP) -> Vec<u8> {
        let mut len = 0u32;
        unsafe {
            let _ = GetLogicalProcessorInformationEx(rel, None, &mut len);
        }
        if len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; len as usize];
        let res = unsafe {
            GetLogicalProcessorInformationEx(
                rel,
                Some(buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()),
                &mut len,
            )
        };
        if res.is_err() {
            if let Some(err) = windows::core::Error::from_thread().code().0.checked_add(0) {
                let _ = (err, ERROR_INSUFFICIENT_BUFFER);
            }
            return Vec::new();
        }
        buf.truncate(len as usize);
        buf
    }

    fn probe_topology_and_cache() -> (u32, u64, u64, u64, usize, usize, Vec<bool>) {
        let mut sockets = 0u32;
        let pkg_buf = query_proc_info(RelationProcessorPackage);
        let mut offset = 0usize;
        while offset + std::mem::size_of::<u32>() * 2 <= pkg_buf.len() {
            let entry = unsafe {
                &*(pkg_buf.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
            };
            if entry.Size == 0 {
                break;
            }
            if entry.Relationship == RelationProcessorPackage {
                sockets += 1;
            }
            offset += entry.Size as usize;
        }

        let mut core_classes: Vec<(u8, usize)> = Vec::new();
        let mut logical_is_p_core = Vec::new();
        let mut has_mixed_classes = false;
        let core_buf = query_proc_info(RelationProcessorCore);
        offset = 0;
        while offset + std::mem::size_of::<u32>() * 2 <= core_buf.len() {
            let entry = unsafe {
                &*(core_buf.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
            };
            if entry.Size == 0 {
                break;
            }
            if entry.Relationship == RelationProcessorCore {
                let proc_rel = unsafe { entry.Anonymous.Processor };
                let eff = proc_rel.EfficiencyClass;
                if eff > 0 {
                    has_mixed_classes = true;
                }
                let mask = proc_rel.GroupMask[0].Mask;
                core_classes.push((eff, mask));
            }
            offset += entry.Size as usize;
        }

        let mut p_cores = 0usize;
        let mut e_cores = 0usize;
        if has_mixed_classes {
            let mut max_bit = 0usize;
            for &(eff, mask) in &core_classes {
                if eff > 0 {
                    p_cores += 1;
                } else {
                    e_cores += 1;
                }
                for bit in 0..usize::BITS as usize {
                    if (mask & (1usize << bit)) != 0 {
                        max_bit = max_bit.max(bit + 1);
                    }
                }
            }
            logical_is_p_core.resize(max_bit, false);
            for &(eff, mask) in &core_classes {
                if eff > 0 {
                    for (bit, is_p) in logical_is_p_core.iter_mut().enumerate().take(max_bit) {
                        if (mask & (1usize << bit)) != 0 {
                            *is_p = true;
                        }
                    }
                }
            }
        }

        let mut l1 = 0u64;
        let mut l2 = 0u64;
        let mut l3 = 0u64;
        let cache_buf = query_proc_info(RelationCache);
        offset = 0;
        while offset + std::mem::size_of::<u32>() * 2 <= cache_buf.len() {
            let entry = unsafe {
                &*(cache_buf.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
            };
            if entry.Size == 0 {
                break;
            }
            if entry.Relationship == RelationCache {
                let cache = unsafe { entry.Anonymous.Cache };
                match cache.Level {
                    1 => l1 += u64::from(cache.CacheSize),
                    2 => l2 += u64::from(cache.CacheSize),
                    3 => l3 += u64::from(cache.CacheSize),
                    _ => {}
                }
            }
            offset += entry.Size as usize;
        }

        (sockets, l1, l2, l3, p_cores, e_cores, logical_is_p_core)
    }

    fn probe_smbios_memory() -> MemoryHardwareInfo {
        let mut info = MemoryHardwareInfo::default();
        let needed = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
        if needed <= 8 {
            return info;
        }
        let mut buf = vec![0u8; needed as usize];
        let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut buf)) };
        if written <= 8 {
            return info;
        }
        let raw_len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
        let table_end = (8 + raw_len).min(written as usize);
        let table = &buf[8..table_end];

        let mut i = 0usize;
        while i + 4 <= table.len() {
            let rec_type = table[i];
            let rec_len = table[i + 1] as usize;
            if rec_len < 4 || i + rec_len > table.len() {
                break;
            }

            let formatted = &table[i..i + rec_len];
            let mut str_pos = i + rec_len;
            let mut strings: Vec<String> = Vec::new();
            while str_pos < table.len() {
                if table[str_pos] == 0 {
                    str_pos += 1;
                    if str_pos < table.len() && table[str_pos] == 0 {
                        str_pos += 1;
                    }
                    break;
                }
                let start = str_pos;
                while str_pos < table.len() && table[str_pos] != 0 {
                    str_pos += 1;
                }
                let text = String::from_utf8_lossy(&table[start..str_pos])
                    .trim()
                    .to_string();
                strings.push(text);
                if str_pos < table.len() {
                    str_pos += 1;
                }
                if str_pos < table.len() && table[str_pos] == 0 {
                    str_pos += 1;
                    break;
                }
            }

            if rec_type == 17 && rec_len >= 0x15 {
                info.total_slots += 1;
                let total_width = u16::from_le_bytes([formatted[0x08], formatted[0x09]]);
                let data_width = u16::from_le_bytes([formatted[0x0A], formatted[0x0B]]);
                let size_word = u16::from_le_bytes([formatted[0x0C], formatted[0x0D]]);
                let form_factor_code = formatted[0x0E];
                let locator_idx = formatted[0x10] as usize;
                let mem_type_code = formatted[0x12];

                let capacity_bytes: u64 = if size_word == 0 || size_word == 0xFFFF {
                    0
                } else if size_word == 0x7FFF && rec_len >= 0x20 {
                    let ext_mb = u32::from_le_bytes([
                        formatted[0x1C],
                        formatted[0x1D],
                        formatted[0x1E],
                        formatted[0x1F],
                    ]) & 0x7FFF_FFFF;
                    u64::from(ext_mb) * 1024 * 1024
                } else if (size_word & 0x8000) != 0 {
                    u64::from(size_word & 0x7FFF) * 1024
                } else {
                    u64::from(size_word) * 1024 * 1024
                };

                if capacity_bytes > 0 {
                    info.used_slots += 1;
                    info.total_installed_bytes += capacity_bytes;

                    if info.form_factor.is_empty() {
                        info.form_factor = match form_factor_code {
                            9 => "DIMM".to_string(),
                            12 => "SODIMM".to_string(),
                            13 => "SRIMM".to_string(),
                            _ => "Módulo".to_string(),
                        };
                    }
                    if info.memory_type.is_empty() {
                        info.memory_type = match mem_type_code {
                            20 => "DDR".to_string(),
                            21 => "DDR2".to_string(),
                            24 => "DDR3".to_string(),
                            26 => "DDR4".to_string(),
                            27 => "LPDDR".to_string(),
                            28 => "LPDDR2".to_string(),
                            29 => "LPDDR3".to_string(),
                            30 => "LPDDR4".to_string(),
                            34 => "DDR5".to_string(),
                            35 => "LPDDR5".to_string(),
                            _ => "RAM".to_string(),
                        };
                    }

                    let speed_mts = if rec_len >= 0x17 {
                        u32::from(u16::from_le_bytes([formatted[0x15], formatted[0x16]]))
                    } else {
                        0
                    };
                    let configured_speed_mts = if rec_len >= 0x22 {
                        let c = u32::from(u16::from_le_bytes([formatted[0x20], formatted[0x21]]));
                        if c > 0 { c } else { speed_mts }
                    } else {
                        speed_mts
                    };
                    if info.configured_speed_mts == 0 && configured_speed_mts > 0 {
                        info.configured_speed_mts = configured_speed_mts;
                    }
                    let voltage_mv = if rec_len >= 0x28 {
                        u16::from_le_bytes([formatted[0x26], formatted[0x27]])
                    } else {
                        0
                    };
                    let manufacturer_idx = if rec_len >= 0x18 {
                        formatted[0x17] as usize
                    } else {
                        0
                    };
                    let part_idx = if rec_len >= 0x1B {
                        formatted[0x1A] as usize
                    } else {
                        0
                    };
                    let ranks = if rec_len >= 0x1C {
                        formatted[0x1B] & 0x0F
                    } else {
                        0
                    };

                    let locator = smbios_str(&strings, locator_idx)
                        .unwrap_or_else(|| format!("Ranura {}", info.total_slots));
                    let manufacturer =
                        smbios_str(&strings, manufacturer_idx).unwrap_or_else(|| "—".to_string());
                    let part_number =
                        smbios_str(&strings, part_idx).unwrap_or_else(|| "—".to_string());

                    info.slots.push(MemorySlotInfo {
                        locator,
                        manufacturer,
                        part_number,
                        capacity_bytes,
                        speed_mts,
                        configured_speed_mts,
                        ranks,
                        data_width_bits: if data_width == 0xFFFF { 64 } else { data_width },
                        total_width_bits: if total_width == 0xFFFF {
                            64
                        } else {
                            total_width
                        },
                        voltage_mv,
                    });
                }
            }

            if rec_type == 127 {
                break;
            }
            i = str_pos;
        }

        info
    }

    fn smbios_str(strings: &[String], index: usize) -> Option<String> {
        if index == 0 {
            return None;
        }
        strings
            .get(index - 1)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown"))
    }

    fn probe_primary_storage() -> Option<StorageHardwareInfo> {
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
                    PropertyId: StorageDeviceProperty,
                    QueryType: PropertyStandardQuery,
                    ..Default::default()
                };
                let mut out_buf = vec![0u8; 1024];
                let mut bytes_returned = 0u32;
                let ok = DeviceIoControl(
                    handle,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    Some((&query as *const STORAGE_PROPERTY_QUERY).cast()),
                    std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                    Some(out_buf.as_mut_ptr().cast::<c_void>()),
                    out_buf.len() as u32,
                    Some(&mut bytes_returned),
                    None,
                )
                .is_ok();

                if !ok || (bytes_returned as usize) < std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>()
                {
                    let _ = CloseHandle(handle);
                    continue;
                }

                let desc = &*(out_buf.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR);
                let vendor = read_c_str(&out_buf, desc.VendorIdOffset as usize);
                let product = read_c_str(&out_buf, desc.ProductIdOffset as usize);
                let firmware = read_c_str(&out_buf, desc.ProductRevisionOffset as usize);
                let serial = read_c_str(&out_buf, desc.SerialNumberOffset as usize);
                let model = match (vendor.is_empty(), product.is_empty()) {
                    (false, false) => format!("{vendor} {product}"),
                    (true, false) => product,
                    (false, true) => vendor,
                    (true, true) => "Unidad física".to_string(),
                };
                let bus_type = match desc.BusType.0 {
                    17 => "NVMe",
                    11 => "SATA",
                    7 => "USB",
                    10 => "SAS",
                    8 => "RAID",
                    3 => "ATA",
                    _ => "Estándar",
                }
                .to_string();

                let capacity_bytes = query_drive_capacity_bytes(handle);
                let (logical_sector_bytes, physical_sector_bytes) =
                    query_storage_prop::<STORAGE_ACCESS_ALIGNMENT_DESCRIPTOR>(
                        handle,
                        StorageAccessAlignmentProperty,
                    )
                    .map(|a| (a.BytesPerLogicalSector, a.BytesPerPhysicalSector))
                    .unwrap_or((512, 4096));
                let trim_enabled = query_storage_prop::<DEVICE_TRIM_DESCRIPTOR>(
                    handle,
                    StorageDeviceTrimProperty,
                )
                .map(|t| t.TrimEnabled)
                .unwrap_or(false);
                let write_cache_enabled = query_storage_prop::<STORAGE_WRITE_CACHE_PROPERTY>(
                    handle,
                    StorageDeviceWriteCacheProperty,
                )
                .map(|w| w.WriteCacheEnabled.0 == 1)
                .unwrap_or(false);

                let _ = CloseHandle(handle);

                return Some(StorageHardwareInfo {
                    model,
                    firmware,
                    serial,
                    bus_type,
                    capacity_bytes,
                    logical_sector_bytes,
                    physical_sector_bytes,
                    trim_enabled,
                    write_cache_enabled,
                });
            }
        }
        None
    }

    unsafe fn query_drive_capacity_bytes(handle: windows::Win32::Foundation::HANDLE) -> u64 {
        let mut geom = DISK_GEOMETRY_EX::default();
        let mut ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
                None,
                0,
                Some((&mut geom as *mut DISK_GEOMETRY_EX).cast()),
                std::mem::size_of::<DISK_GEOMETRY_EX>() as u32,
                Some(&mut ret),
                None,
            )
        }
        .is_ok();
        if ok && geom.DiskSize > 0 {
            geom.DiskSize as u64
        } else {
            0
        }
    }

    unsafe fn query_storage_prop<T: Default + Copy>(
        handle: windows::Win32::Foundation::HANDLE,
        prop_id: STORAGE_PROPERTY_ID,
    ) -> Option<T> {
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: prop_id,
            QueryType: PropertyStandardQuery,
            ..Default::default()
        };
        let mut out = T::default();
        let mut ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some((&query as *const STORAGE_PROPERTY_QUERY).cast()),
                std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                Some((&mut out as *mut T).cast()),
                std::mem::size_of::<T>() as u32,
                Some(&mut ret),
                None,
            )
        }
        .is_ok();
        ok.then_some(out)
    }

    pub fn probe_nvme_smart() -> Option<NvmeSmartInfo> {
        const LOG_LEN: usize = 512;
        let query_hdr = std::mem::offset_of!(STORAGE_PROPERTY_QUERY, AdditionalParameters);
        let proto_len = std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
        let total_len = query_hdr + proto_len + LOG_LEN;

        for idx in 0..4u32 {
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

                let mut buf = vec![0u8; total_len];
                let q_ptr = buf.as_mut_ptr().cast::<STORAGE_PROPERTY_QUERY>();
                (*q_ptr).PropertyId = StorageAdapterProtocolSpecificProperty;
                (*q_ptr).QueryType = PropertyStandardQuery;

                let spec_ptr = buf
                    .as_mut_ptr()
                    .add(query_hdr)
                    .cast::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
                (*spec_ptr).ProtocolType = ProtocolTypeNvme;
                (*spec_ptr).DataType = NVMeDataTypeLogPage.0 as u32;
                (*spec_ptr).ProtocolDataRequestValue = 0x02;
                (*spec_ptr).ProtocolDataRequestSubValue = 0;
                (*spec_ptr).ProtocolDataOffset = proto_len as u32;
                (*spec_ptr).ProtocolDataLength = LOG_LEN as u32;

                let mut bytes_returned = 0u32;
                let ok = DeviceIoControl(
                    handle,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    Some(buf.as_ptr().cast()),
                    total_len as u32,
                    Some(buf.as_mut_ptr().cast()),
                    total_len as u32,
                    Some(&mut bytes_returned),
                    None,
                )
                .is_ok();
                let _ = CloseHandle(handle);

                if !ok {
                    continue;
                }

                let desc_hdr =
                    std::mem::offset_of!(STORAGE_PROTOCOL_DATA_DESCRIPTOR, ProtocolSpecificData);
                if (bytes_returned as usize) < desc_hdr + proto_len {
                    continue;
                }
                let out_desc = &*(buf.as_ptr().cast::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>());
                let payload_start =
                    desc_hdr + out_desc.ProtocolSpecificData.ProtocolDataOffset as usize;
                let payload_len = out_desc.ProtocolSpecificData.ProtocolDataLength as usize;
                if payload_len < 232 || payload_start + 232 > buf.len() {
                    continue;
                }

                let st = GetLocalTime();
                let read_time_hms = format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond);
                let page = &buf[payload_start..payload_start + payload_len.min(LOG_LEN)];

                let mut temp_sensors_k = [0u16; 8];
                for (i, slot) in temp_sensors_k.iter_mut().enumerate() {
                    let off = 200 + i * 2;
                    *slot = u16::from_le_bytes([page[off], page[off + 1]]);
                }

                return Some(NvmeSmartInfo {
                    drive_index: idx,
                    read_time_hms,
                    critical_warning: page[0],
                    composite_temp_k: u16::from_le_bytes([page[1], page[2]]),
                    available_spare: page[3],
                    available_spare_threshold: page[4],
                    percentage_used: page[5],
                    data_units_read: read_u128_le(page, 32),
                    data_units_written: read_u128_le(page, 48),
                    host_read_commands: read_u128_le(page, 64),
                    host_write_commands: read_u128_le(page, 80),
                    controller_busy_time_mins: read_u128_le(page, 96),
                    power_cycles: read_u128_le(page, 112),
                    power_on_hours: read_u128_le(page, 128),
                    unsafe_shutdowns: read_u128_le(page, 144),
                    media_errors: read_u128_le(page, 160),
                    num_err_log_entries: read_u128_le(page, 176),
                    warning_temp_time_mins: read_u32_le(page, 192),
                    critical_temp_time_mins: read_u32_le(page, 196),
                    temp_sensors_k,
                    thermal_mgmt_t1_transitions: read_u32_le(page, 216),
                    thermal_mgmt_t2_transitions: read_u32_le(page, 220),
                    thermal_mgmt_t1_total_secs: read_u32_le(page, 224),
                    thermal_mgmt_t2_total_secs: read_u32_le(page, 228),
                });
            }
        }
        None
    }

    fn read_u128_le(buf: &[u8], offset: usize) -> u128 {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&buf[offset..offset + 16]);
        u128::from_le_bytes(bytes)
    }

    fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes([
            buf[offset],
            buf[offset + 1],
            buf[offset + 2],
            buf[offset + 3],
        ])
    }

    fn read_c_str(buf: &[u8], offset: usize) -> String {
        if offset == 0 || offset >= buf.len() {
            return String::new();
        }
        let slice = &buf[offset..];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(&slice[..end]).trim().to_string()
    }

    fn probe_network_adapters() -> Vec<NetworkAdapterInfo> {
        let mut size = 16 * 1024u32;
        let mut buf = vec![0u8; size as usize];
        let mut ret = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                GAA_FLAG_INCLUDE_PREFIX,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            )
        };
        if ret == ERROR_BUFFER_OVERFLOW.0 && size > 0 {
            buf.resize(size as usize, 0);
            ret = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC.0 as u32,
                    GAA_FLAG_INCLUDE_PREFIX,
                    None,
                    Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                    &mut size,
                )
            };
        }
        if ret != 0 {
            return Vec::new();
        }

        let mut list = Vec::new();
        let mut ptr = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !ptr.is_null() {
            let a = unsafe { &*ptr };
            // Skip software loopback adapters (IfType 24).
            if a.IfType != 24 {
                let is_up = a.OperStatus == IfOperStatusUp;
                let friendly_name = read_pwstr(a.FriendlyName.0);
                let description = read_pwstr(a.Description.0);
                let connection_type = match a.IfType {
                    6 => "Ethernet".to_string(),
                    71 => "Wi-Fi".to_string(),
                    _ => "Red".to_string(),
                };
                let link_speed_bps = if a.ReceiveLinkSpeed < u64::MAX && a.ReceiveLinkSpeed > 0 {
                    a.ReceiveLinkSpeed
                } else if a.TransmitLinkSpeed < u64::MAX && a.TransmitLinkSpeed > 0 {
                    a.TransmitLinkSpeed
                } else {
                    0
                };
                let mac_len = (a.PhysicalAddressLength as usize).min(8);
                let mac_address = if mac_len > 0 {
                    a.PhysicalAddress[..mac_len]
                        .iter()
                        .map(|b| format!("{b:02X}"))
                        .collect::<Vec<_>>()
                        .join("-")
                } else {
                    String::new()
                };

                let mut ipv4_addrs = Vec::new();
                let mut ipv6_addrs = Vec::new();
                let mut u_ptr = a.FirstUnicastAddress;
                while !u_ptr.is_null() {
                    let u = unsafe { &*u_ptr };
                    let sa = u.Address.lpSockaddr;
                    if !sa.is_null() {
                        let family = unsafe { (*sa).sa_family };
                        if family == AF_INET {
                            let s4 = unsafe { &*(sa as *const SOCKADDR_IN) };
                            let octets = unsafe { s4.sin_addr.S_un.S_un_b };
                            ipv4_addrs.push(format!(
                                "{}.{}.{}.{}",
                                octets.s_b1, octets.s_b2, octets.s_b3, octets.s_b4
                            ));
                        } else if family == AF_INET6 {
                            let s6 = unsafe { &*(sa as *const SOCKADDR_IN6) };
                            let bytes = unsafe { s6.sin6_addr.u.Byte };
                            let addr = std::net::Ipv6Addr::from(bytes);
                            ipv6_addrs.push(addr.to_string());
                        }
                    }
                    u_ptr = u.Next;
                }

                list.push(NetworkAdapterInfo {
                    friendly_name,
                    description,
                    connection_type,
                    link_speed_bps,
                    ipv4_addrs,
                    ipv6_addrs,
                    mac_address,
                    is_up,
                });
            }
            ptr = a.Next;
        }

        list.sort_by(|a, b| {
            b.is_up
                .cmp(&a.is_up)
                .then_with(|| b.ipv4_addrs.len().cmp(&a.ipv4_addrs.len()))
                .then_with(|| b.link_speed_bps.cmp(&a.link_speed_bps))
        });
        list
    }

    fn read_pwstr(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *ptr.add(len) != 0 && len < 512 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
                .trim()
                .to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_hardware_info_runs_cleanly() {
        let hw = read_hardware_info();
        assert!(!hw.cpu.vendor.is_empty() || cfg!(not(windows)));
        assert!(hw.cpu.sockets >= 1 || cfg!(not(windows)));
    }

    #[test]
    fn read_nvme_smart_runs_cleanly() {
        if let Some(smart) = read_nvme_smart() {
            assert!(smart.available_spare <= 100);
            if let Some(c) = smart.composite_temp_c() {
                assert!((-40.0..=150.0).contains(&c));
            }
        }
    }
}

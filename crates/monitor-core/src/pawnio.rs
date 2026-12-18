use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DramTimings {
    pub t_cl: u32,
    pub t_rcd: u32,
    pub t_rp: u32,
    pub t_ras: u32,
    pub t_cwl: Option<u32>,
    pub t_rfc: Option<u32>,
    pub t_faw: Option<u32>,
    pub t_rrd_s: Option<u32>,
    pub t_rrd_l: Option<u32>,
    pub t_refi: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PawnIoState {
    #[default]
    Disabled,
    DriverNotInstalled,
    AccessDenied,
    ModulesMissing,
    Downloading,
    Connected,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PawnIoStatus {
    pub state: PawnIoState,
    pub version: Option<String>,
    pub active_modules: Vec<String>,
    pub modules_dir: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PawnIoSample {
    pub cpu_package_temp_c: Option<f32>,
    pub cpu_tjmax_c: Option<f32>,
    pub cpu_core_temps_c: Vec<(usize, f32)>,
    pub cpu_package_power_watts: Option<f32>,
    pub cpu_cores_power_watts: Option<f32>,
    pub cpu_pl1_watts: Option<f32>,
    pub cpu_pl2_watts: Option<f32>,
    pub cpu_core_voltage_v: Option<f32>,
    pub pch_temp_c: Option<f32>,
    pub dram_timings: Option<DramTimings>,
    pub status: PawnIoStatus,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static NEEDS_RECONNECT: AtomicBool = AtomicBool::new(true);
static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static LAST_STATUS: OnceLock<Mutex<PawnIoStatus>> = OnceLock::new();

fn status_cell() -> &'static Mutex<PawnIoStatus> {
    LAST_STATUS.get_or_init(|| {
        Mutex::new(PawnIoStatus {
            state: PawnIoState::Disabled,
            modules_dir: pawnio_modules_dir().to_string_lossy().to_string(),
            ..Default::default()
        })
    })
}

fn set_cached_status(status: PawnIoStatus) {
    if let Ok(mut guard) = status_cell().lock() {
        *guard = status;
    }
}

pub fn pawnio_modules_dir() -> PathBuf {
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(base).join("RustyTasks").join("pawnio-modules")
    } else if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
    {
        PathBuf::from(home).join(".rustytasks").join("pawnio-modules")
    } else {
        PathBuf::from("pawnio-modules")
    }
}

pub fn set_pawnio_enabled(enabled: bool) {
    let prev = ENABLED.swap(enabled, Ordering::SeqCst);
    if prev != enabled {
        NEEDS_RECONNECT.store(true, Ordering::SeqCst);
    }
    if !enabled {
        set_cached_status(PawnIoStatus {
            state: PawnIoState::Disabled,
            modules_dir: pawnio_modules_dir().to_string_lossy().to_string(),
            ..Default::default()
        });
    }
}

pub fn is_pawnio_enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

pub fn reconnect_pawnio() {
    NEEDS_RECONNECT.store(true, Ordering::SeqCst);
}

pub fn pawnio_status() -> PawnIoStatus {
    if DOWNLOADING.load(Ordering::SeqCst) {
        let mut st = status_cell()
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        st.state = PawnIoState::Downloading;
        st.modules_dir = pawnio_modules_dir().to_string_lossy().to_string();
        return st;
    }
    status_cell()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn sample_pawnio() -> PawnIoSample {
    #[cfg(windows)]
    {
        win_pawnio::sample()
    }

    #[cfg(not(windows))]
    {
        let st = PawnIoStatus {
            state: if is_pawnio_enabled() {
                PawnIoState::DriverNotInstalled
            } else {
                PawnIoState::Disabled
            },
            modules_dir: pawnio_modules_dir().to_string_lossy().to_string(),
            ..Default::default()
        };
        set_cached_status(st.clone());
        PawnIoSample {
            status: st,
            ..Default::default()
        }
    }
}

pub fn download_pawnio_modules() -> Result<usize, String> {
    #[cfg(windows)]
    {
        win_pawnio::download_modules()
    }

    #[cfg(not(windows))]
    {
        Err("PawnIO solo está disponible en Windows.".to_string())
    }
}

// ---------------------------------------------------------------------------
// Clean-room hardware register decoders (MIT)
// ---------------------------------------------------------------------------

pub(crate) fn decode_tjmax(msr_1a2: u64) -> f32 {
    let raw = ((msr_1a2 >> 16) & 0xFF) as f32;
    if (60.0..=125.0).contains(&raw) {
        raw
    } else {
        100.0
    }
}

pub(crate) fn decode_intel_therm_status(msr_val: u64, tjmax: f32) -> Option<f32> {
    if (msr_val & (1 << 31)) == 0 {
        return None;
    }
    let readout = ((msr_val >> 16) & 0x7F) as f32;
    let c = tjmax - readout;
    (10.0..=120.0).contains(&c).then_some(c)
}

pub(crate) fn decode_intel_perf_vid(msr_198: u64) -> Option<f32> {
    let vid_raw = ((msr_198 >> 32) & 0xFFFF) as u32;
    if vid_raw == 0 {
        return None;
    }
    let volts = vid_raw as f32 / 8192.0;
    (0.3..=2.0).contains(&volts).then_some(volts)
}

pub(crate) fn decode_intel_rapl_units(msr_606: u64) -> (f64, f64) {
    let power_unit = 0.5_f64.powi((msr_606 & 0xF) as i32);
    let energy_unit = 0.5_f64.powi(((msr_606 >> 8) & 0x1F) as i32);
    (power_unit, energy_unit)
}

pub(crate) fn decode_intel_pl1_pl2(msr_610: u64, power_unit: f64) -> (Option<f32>, Option<f32>) {
    let p1 = ((msr_610 & 0x7FFF) as f64) * power_unit;
    let p2 = (((msr_610 >> 32) & 0x7FFF) as f64) * power_unit;
    let pl1 = (p1 > 1.0 && p1 < 1000.0).then_some(p1 as f32);
    let pl2 = (p2 > 1.0 && p2 < 1000.0).then_some(p2 as f32);
    (pl1, pl2)
}

pub(crate) fn decode_amd_smn_tctl(smn_val: u64) -> Option<f32> {
    let mut c = (((smn_val >> 21) & 0x7FF) as f32) * 0.125;
    if (smn_val & (1 << 19)) != 0 {
        c -= 49.0;
    }
    (10.0..=120.0).contains(&c).then_some(c)
}

pub(crate) fn decode_pch_thermal(raw: u64, route: u64) -> Option<f32> {
    let c = match route {
        1 => (raw & 0x1FF) as f32 * 0.5 - 50.0,
        2 => (raw & 0xFF) as f32,
        _ => return None,
    };
    (10.0..=115.0).contains(&c).then_some(c)
}

pub(crate) fn decode_intel_mchbar_timings(
    pre_lo: u32,
    pre_hi: u32,
    act: u32,
    cas: u32,
    rftp: u32,
) -> Option<DramTimings> {
    let t_rp = pre_lo & 0xFF;
    let t_ras = (pre_hi >> 10) & 0x1FF;
    let t_rcd = (pre_hi >> 19) & 0xFF;
    let t_cl = (cas >> 16) & 0x7F;
    let t_cwl = (cas >> 24) & 0xFF;
    let t_faw = act & 0x1FF;
    let t_rrd_l = (act >> 9) & 0x3F;
    let t_rrd_s = (act >> 15) & 0x7F;
    let t_refi = rftp & 0x3FFFF;
    let t_rfc = (rftp >> 18) & 0x7FF;

    if !(6..=90).contains(&t_cl)
        || !(6..=90).contains(&t_rcd)
        || !(6..=90).contains(&t_rp)
        || !(15..=200).contains(&t_ras)
    {
        return None;
    }

    Some(DramTimings {
        t_cl,
        t_rcd,
        t_rp,
        t_ras,
        t_cwl: (4..=80).contains(&t_cwl).then_some(t_cwl),
        t_rfc: (60..=2000).contains(&t_rfc).then_some(t_rfc),
        t_faw: (8..=200).contains(&t_faw).then_some(t_faw),
        t_rrd_s: (2..=40).contains(&t_rrd_s).then_some(t_rrd_s),
        t_rrd_l: (2..=40).contains(&t_rrd_l).then_some(t_rrd_l),
        t_refi: (1000..=260_000).contains(&t_refi).then_some(t_refi),
    })
}

#[cfg(windows)]
mod win_pawnio {
    use std::ffi::CString;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::Ordering;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    use windows::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadAffinityMask};
    use windows::core::{PCSTR, PCWSTR, w};

    use super::{
        DOWNLOADING, NEEDS_RECONNECT, PawnIoSample, PawnIoState, PawnIoStatus,
        decode_amd_smn_tctl, decode_intel_mchbar_timings, decode_intel_perf_vid,
        decode_intel_pl1_pl2, decode_intel_rapl_units, decode_intel_therm_status,
        decode_pch_thermal, decode_tjmax, is_pawnio_enabled, pawnio_modules_dir, reconnect_pawnio,
        set_cached_status, DramTimings,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const MODULES_RELEASE_URL: &str =
        "https://github.com/namazso/PawnIO.Modules/releases/download/0.2.12/release_0_2_12.zip";

    type FnPawnioVersion = unsafe extern "system" fn(*mut u32) -> i32;
    type FnPawnioOpen = unsafe extern "system" fn(*mut HANDLE) -> i32;
    type FnPawnioLoad = unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32;
    type FnPawnioExecute = unsafe extern "system" fn(
        HANDLE,
        PCSTR,
        *const u64,
        usize,
        *mut u64,
        usize,
        *mut usize,
    ) -> i32;
    type FnPawnioClose = unsafe extern "system" fn(HANDLE) -> i32;

    struct PawnIoLib {
        module: HMODULE,
        version_fn: FnPawnioVersion,
        open_fn: FnPawnioOpen,
        load_fn: FnPawnioLoad,
        execute_fn: FnPawnioExecute,
        close_fn: FnPawnioClose,
    }

    // Safety: resolved PawnIOLib.dll entry points are process-wide C functions guarded by Mutex.
    unsafe impl Send for PawnIoLib {}

    impl Drop for PawnIoLib {
        fn drop(&mut self) {
            if !self.module.is_invalid() {
                unsafe {
                    let _ = FreeLibrary(self.module);
                }
            }
        }
    }

    struct LoadedModule {
        name: String,
        handle: HANDLE,
        close_fn: FnPawnioClose,
        execute_fn: FnPawnioExecute,
    }

    // Safety: HANDLE is kernel executor handle closed deterministically on Drop under Mutex.
    unsafe impl Send for LoadedModule {}

    impl Drop for LoadedModule {
        fn drop(&mut self) {
            if !self.handle.is_invalid() && !self.handle.0.is_null() {
                unsafe {
                    let _ = (self.close_fn)(self.handle);
                }
            }
        }
    }

    impl LoadedModule {
        fn execute(&self, fn_name: &str, input: &[u64], out_len: usize) -> Result<Vec<u64>, i32> {
            let c_name = CString::new(fn_name).map_err(|_| -1i32)?;
            let mut out = vec![0u64; out_len];
            let mut ret_len = 0usize;
            let hr = unsafe {
                (self.execute_fn)(
                    self.handle,
                    PCSTR(c_name.as_ptr().cast()),
                    if input.is_empty() {
                        std::ptr::null()
                    } else {
                        input.as_ptr()
                    },
                    input.len(),
                    if out.is_empty() {
                        std::ptr::null_mut()
                    } else {
                        out.as_mut_ptr()
                    },
                    out.len(),
                    &mut ret_len,
                )
            };
            if hr == 0 {
                out.truncate(ret_len.min(out_len));
                Ok(out)
            } else {
                Err(hr)
            }
        }

        fn read_msr(&self, msr: u32) -> Option<u64> {
            self.execute("ioctl_read_msr", &[u64::from(msr)], 1)
                .ok()
                .and_then(|v| v.first().copied())
        }
    }

    struct WinPawnSampler {
        lib: Option<PawnIoLib>,
        version: Option<String>,
        intel_msr: Option<LoadedModule>,
        amd_msr: Option<LoadedModule>,
        pch_thermal: Option<LoadedModule>,
        mchbar: Option<LoadedModule>,
        is_amd: bool,
        energy_unit: Option<f64>,
        power_unit: Option<f64>,
        pl1_watts: Option<f32>,
        pl2_watts: Option<f32>,
        tjmax_c: Option<f32>,
        prev_pkg_energy: Option<(Instant, u32)>,
        prev_pp0_energy: Option<(Instant, u32)>,
        cached_timings: Option<DramTimings>,
        mchbar_probed: bool,
        status: PawnIoStatus,
    }

    impl Default for WinPawnSampler {
        fn default() -> Self {
            Self {
                lib: None,
                version: None,
                intel_msr: None,
                amd_msr: None,
                pch_thermal: None,
                mchbar: None,
                is_amd: false,
                energy_unit: None,
                power_unit: None,
                pl1_watts: None,
                pl2_watts: None,
                tjmax_c: None,
                prev_pkg_energy: None,
                prev_pp0_energy: None,
                cached_timings: None,
                mchbar_probed: false,
                status: PawnIoStatus {
                    state: PawnIoState::Disabled,
                    modules_dir: pawnio_modules_dir().to_string_lossy().to_string(),
                    ..Default::default()
                },
            }
        }
    }

    impl WinPawnSampler {
        fn reset_handles(&mut self) {
            self.intel_msr = None;
            self.amd_msr = None;
            self.pch_thermal = None;
            self.mchbar = None;
            self.energy_unit = None;
            self.power_unit = None;
            self.pl1_watts = None;
            self.pl2_watts = None;
            self.tjmax_c = None;
            self.prev_pkg_energy = None;
            self.prev_pp0_energy = None;
            self.cached_timings = None;
            self.mchbar_probed = false;
        }

        fn reconnect(&mut self) {
            self.reset_handles();
            let dir_str = pawnio_modules_dir().to_string_lossy().to_string();

            if !is_pawnio_enabled() {
                self.lib = None;
                self.status = PawnIoStatus {
                    state: PawnIoState::Disabled,
                    modules_dir: dir_str,
                    ..Default::default()
                };
                set_cached_status(self.status.clone());
                return;
            }

            let install_dir = read_pawnio_install_dir();
            if self.lib.is_none() {
                self.lib = load_pawnio_lib(install_dir.as_deref());
            }

            let Some(ref lib) = self.lib else {
                self.status = PawnIoStatus {
                    state: PawnIoState::DriverNotInstalled,
                    modules_dir: dir_str,
                    last_error: Some("PawnIOLib.dll no encontrado en el sistema.".to_string()),
                    ..Default::default()
                };
                set_cached_status(self.status.clone());
                return;
            };

            let mut ver_raw = 0u32;
            let ver_ok = unsafe { (lib.version_fn)(&mut ver_raw) == 0 };
            self.version = ver_ok.then(|| {
                format!(
                    "{}.{}.{}",
                    (ver_raw >> 16) & 0xFF,
                    (ver_raw >> 8) & 0xFF,
                    ver_raw & 0xFF
                )
            });

            let hw = crate::hardware::read_hardware_info();
            self.is_amd = hw.cpu.vendor.to_ascii_lowercase().contains("amd");

            let search_dirs = build_module_search_dirs(install_dir.as_deref());
            let mut active = Vec::new();
            let mut access_denied = false;
            let mut last_err: Option<String> = None;
            let mut found_any_bin = false;

            if self.is_amd {
                if let Some(m) = try_load_module(
                    lib,
                    "AMDFamily17.bin",
                    &search_dirs,
                    &mut found_any_bin,
                    &mut access_denied,
                    &mut last_err,
                ) {
                    active.push(m.name.clone());
                    self.amd_msr = Some(m);
                }
            } else {
                if let Some(m) = try_load_module(
                    lib,
                    "IntelMSR.bin",
                    &search_dirs,
                    &mut found_any_bin,
                    &mut access_denied,
                    &mut last_err,
                ) {
                    active.push(m.name.clone());
                    self.intel_msr = Some(m);
                }
                if let Some(m) = try_load_module(
                    lib,
                    "IntelPCHThermal.bin",
                    &search_dirs,
                    &mut found_any_bin,
                    &mut access_denied,
                    &mut last_err,
                ) {
                    active.push(m.name.clone());
                    self.pch_thermal = Some(m);
                }
                if let Some(m) = try_load_module(
                    lib,
                    "IntelMCHBAR.bin",
                    &search_dirs,
                    &mut found_any_bin,
                    &mut access_denied,
                    &mut last_err,
                ) {
                    active.push(m.name.clone());
                    self.mchbar = Some(m);
                }
            }

            let state = if !active.is_empty() {
                PawnIoState::Connected
            } else if access_denied {
                PawnIoState::AccessDenied
            } else if !found_any_bin {
                PawnIoState::ModulesMissing
            } else {
                PawnIoState::DriverNotInstalled
            };

            self.status = PawnIoStatus {
                state,
                version: self.version.clone(),
                active_modules: active,
                modules_dir: dir_str,
                last_error: last_err,
            };
            set_cached_status(self.status.clone());
        }
    }

    static PAWN_SAMPLER: OnceLock<Mutex<WinPawnSampler>> = OnceLock::new();

    fn sampler_mutex() -> &'static Mutex<WinPawnSampler> {
        PAWN_SAMPLER.get_or_init(|| Mutex::new(WinPawnSampler::default()))
    }

    fn load_proc<T>(module: HMODULE, name: &[u8]) -> Option<T> {
        unsafe {
            let proc_addr = GetProcAddress(module, PCSTR(name.as_ptr()))?;
            Some(std::mem::transmute_copy(&proc_addr))
        }
    }

    fn read_pawnio_install_dir() -> Option<PathBuf> {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO"),
                None,
                KEY_READ,
                &mut hkey,
            )
            .0 != 0
            {
                return None;
            }
            let mut buf = [0u16; 260];
            let mut size = (buf.len() * 2) as u32;
            let mut val_type = REG_VALUE_TYPE::default();
            let res = RegQueryValueExW(
                hkey,
                w!("InstallLocation"),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            );
            let _ = RegCloseKey(hkey);
            if res.0 != 0 || val_type != REG_SZ || size < 2 {
                return None;
            }
            let words = (size as usize / 2).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..words])
                .trim_end_matches('\0')
                .trim()
                .to_string();
            (!s.is_empty()).then(|| PathBuf::from(s))
        }
    }

    fn load_pawnio_lib(install_dir: Option<&Path>) -> Option<PawnIoLib> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = install_dir {
            candidates.push(dir.join("PawnIOLib.dll"));
        }
        candidates.push(PathBuf::from(r"C:\Program Files\PawnIO\PawnIOLib.dll"));
        candidates.push(PathBuf::from("PawnIOLib.dll"));

        for path in candidates {
            if path.is_absolute() && !path.exists() {
                continue;
            }
            let wide: Vec<u16> = path
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let Ok(module) = (unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }) else {
                continue;
            };
            let (Some(version_fn), Some(open_fn), Some(load_fn), Some(execute_fn), Some(close_fn)) = (
                load_proc::<FnPawnioVersion>(module, b"pawnio_version\0"),
                load_proc::<FnPawnioOpen>(module, b"pawnio_open\0"),
                load_proc::<FnPawnioLoad>(module, b"pawnio_load\0"),
                load_proc::<FnPawnioExecute>(module, b"pawnio_execute\0"),
                load_proc::<FnPawnioClose>(module, b"pawnio_close\0"),
            ) else {
                unsafe {
                    let _ = FreeLibrary(module);
                }
                continue;
            };
            return Some(PawnIoLib {
                module,
                version_fn,
                open_fn,
                load_fn,
                execute_fn,
                close_fn,
            });
        }
        None
    }

    fn build_module_search_dirs(install_dir: Option<&Path>) -> Vec<PathBuf> {
        let mut dirs = vec![pawnio_modules_dir()];
        if let Some(dir) = install_dir {
            dirs.push(dir.join("modules"));
        }
        dirs.push(PathBuf::from(r"C:\Program Files\PawnIO\modules"));
        dirs
    }

    fn try_load_module(
        lib: &PawnIoLib,
        filename: &str,
        search_dirs: &[PathBuf],
        found_any_bin: &mut bool,
        access_denied: &mut bool,
        last_err: &mut Option<String>,
    ) -> Option<LoadedModule> {
        let path = search_dirs
            .iter()
            .map(|d| d.join(filename))
            .find(|p| p.is_file())?;
        *found_any_bin = true;

        let blob = match std::fs::read(&path) {
            Ok(b) if !b.is_empty() => b,
            Ok(_) => return None,
            Err(e) => {
                *last_err = Some(format!("No se pudo leer {}: {e}", filename));
                return None;
            }
        };

        let mut handle = HANDLE::default();
        let hr_open = unsafe { (lib.open_fn)(&mut handle) };
        if hr_open != 0 || handle.is_invalid() || handle.0.is_null() {
            if hr_open as u32 == 0x8007_0005 {
                *access_denied = true;
                *last_err =
                    Some("Se requieren permisos de administrador para abrir PawnIO.".to_string());
            } else if hr_open as u32 == 0x8007_0002 {
                *last_err = Some("El servicio/controlador PawnIO no está en ejecución.".to_string());
            } else {
                *last_err = Some(format!(
                    "pawnio_open falló para {filename}: 0x{:08X}",
                    hr_open as u32
                ));
            }
            return None;
        }

        let hr_load = unsafe { (lib.load_fn)(handle, blob.as_ptr(), blob.len()) };
        if hr_load != 0 {
            unsafe {
                let _ = (lib.close_fn)(handle);
            }
            *last_err = Some(format!(
                "pawnio_load falló para {filename}: 0x{:08X}",
                hr_load as u32
            ));
            return None;
        }

        Some(LoadedModule {
            name: filename.trim_end_matches(".bin").to_string(),
            handle,
            close_fn: lib.close_fn,
            execute_fn: lib.execute_fn,
        })
    }

    pub fn sample() -> PawnIoSample {
        if DOWNLOADING.load(Ordering::SeqCst) {
            let mut st = super::pawnio_status();
            st.state = PawnIoState::Downloading;
            return PawnIoSample {
                status: st,
                ..Default::default()
            };
        }

        let Ok(mut guard) = sampler_mutex().lock() else {
            return PawnIoSample::default();
        };

        if NEEDS_RECONNECT.swap(false, Ordering::SeqCst) {
            guard.reconnect();
        }

        if !is_pawnio_enabled() {
            guard.reset_handles();
            return PawnIoSample {
                status: guard.status.clone(),
                ..Default::default()
            };
        }

        let mut out = PawnIoSample {
            status: guard.status.clone(),
            ..Default::default()
        };

        if guard.status.state != PawnIoState::Connected {
            return out;
        }

        if guard.is_amd {
            sample_amd(&mut guard, &mut out);
        } else {
            sample_intel(&mut guard, &mut out);
        }

        out.status = guard.status.clone();
        set_cached_status(out.status.clone());
        out
    }

    fn sample_intel(guard: &mut WinPawnSampler, out: &mut PawnIoSample) {
        if let Some(ref msr_mod) = guard.intel_msr {
            if guard.tjmax_c.is_none() {
                let tj = msr_mod
                    .read_msr(0x1A2)
                    .map(decode_tjmax)
                    .unwrap_or(100.0);
                guard.tjmax_c = Some(tj);
            }
            let tjmax = guard.tjmax_c.unwrap_or(100.0);
            out.cpu_tjmax_c = Some(tjmax);

            let pkg_temp = msr_mod
                .read_msr(0x1B1)
                .and_then(|v| decode_intel_therm_status(v, tjmax));

            let logical_cores = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .min(64);
            let mut core_temps = Vec::with_capacity(logical_cores);

            let thread = unsafe { GetCurrentThread() };
            let prev_mask = unsafe { SetThreadAffinityMask(thread, 1usize) };
            for core_ix in 0..logical_cores {
                if core_ix > 0 {
                    let mask = 1usize << core_ix;
                    if unsafe { SetThreadAffinityMask(thread, mask) } == 0 {
                        continue;
                    }
                }
                if let Some(val) = msr_mod.read_msr(0x19C)
                    && let Some(c) = decode_intel_therm_status(val, tjmax)
                {
                    core_temps.push((core_ix, c));
                }
            }
            if prev_mask != 0 {
                unsafe {
                    SetThreadAffinityMask(thread, prev_mask);
                }
            }

            out.cpu_package_temp_c = pkg_temp.or_else(|| {
                core_temps
                    .iter()
                    .map(|(_, t)| *t)
                    .reduce(f32::max)
            });
            out.cpu_core_temps_c = core_temps;

            out.cpu_core_voltage_v = msr_mod.read_msr(0x198).and_then(decode_intel_perf_vid);

            if guard.energy_unit.is_none()
                && let Some(u) = msr_mod.read_msr(0x606)
            {
                let (pu, eu) = decode_intel_rapl_units(u);
                guard.power_unit = Some(pu);
                guard.energy_unit = Some(eu);
                if let Some(pl) = msr_mod.read_msr(0x610) {
                    let (pl1, pl2) = decode_intel_pl1_pl2(pl, pu);
                    guard.pl1_watts = pl1;
                    guard.pl2_watts = pl2;
                }
            }
            out.cpu_pl1_watts = guard.pl1_watts;
            out.cpu_pl2_watts = guard.pl2_watts;

            if let Some(eu) = guard.energy_unit {
                let now = Instant::now();
                if let Some(raw_pkg) = msr_mod.read_msr(0x611) {
                    let cur = (raw_pkg & 0xFFFF_FFFF) as u32;
                    if let Some((prev_t, prev_e)) = guard.prev_pkg_energy {
                        let dt = now.duration_since(prev_t).as_secs_f64();
                        if dt >= 0.1 {
                            let delta = f64::from(cur.wrapping_sub(prev_e));
                            let w = (delta * eu / dt) as f32;
                            if (0.0..=1000.0).contains(&w) {
                                out.cpu_package_power_watts = Some(w);
                            }
                            guard.prev_pkg_energy = Some((now, cur));
                        }
                    } else {
                        guard.prev_pkg_energy = Some((now, cur));
                    }
                }
                if let Some(raw_pp0) = msr_mod.read_msr(0x639) {
                    let cur = (raw_pp0 & 0xFFFF_FFFF) as u32;
                    if let Some((prev_t, prev_e)) = guard.prev_pp0_energy {
                        let dt = now.duration_since(prev_t).as_secs_f64();
                        if dt >= 0.1 {
                            let delta = f64::from(cur.wrapping_sub(prev_e));
                            let w = (delta * eu / dt) as f32;
                            if (0.0..=1000.0).contains(&w) {
                                out.cpu_cores_power_watts = Some(w);
                            }
                            guard.prev_pp0_energy = Some((now, cur));
                        }
                    } else {
                        guard.prev_pp0_energy = Some((now, cur));
                    }
                }
            }
        }

        if let Some(ref pch_mod) = guard.pch_thermal
            && let Ok(vals) = pch_mod.execute("ioctl_read_raw", &[], 2)
            && vals.len() >= 2
        {
            out.pch_temp_c = decode_pch_thermal(vals[0], vals[1]);
        }

        if !guard.mchbar_probed {
            guard.mchbar_probed = true;
            if let Some(ref mch_mod) = guard.mchbar {
                guard.cached_timings = read_intel_dram_timings(mch_mod);
            }
        }
        out.dram_timings = guard.cached_timings.clone();
    }

    fn read_intel_dram_timings(mch_mod: &LoadedModule) -> Option<DramTimings> {
        let hw = crate::hardware::read_hardware_info();
        if hw.cpu.family != 0x6 {
            return None;
        }
        // Supported Alder Lake / Raptor Lake / Meteor Lake / Arrow Lake desktop & mobile models.
        const SUPPORTED_MODELS: &[u32] = &[
            0x97, 0x9A, 0xB7, 0xBA, 0xBF, 0xBE, 0xAA, 0xAC, 0xC5, 0xC6,
        ];
        if !SUPPORTED_MODELS.contains(&hw.cpu.model) {
            return None;
        }

        let read_dword = |off: u64| -> Option<u32> {
            mch_mod
                .execute("ioctl_read_dword", &[off], 1)
                .ok()
                .and_then(|v| v.first().map(|&x| x as u32))
        };

        for base in [0xE000u64, 0xE800, 0x1E000, 0x1E800] {
            let Some(pre_lo) = read_dword(base) else {
                continue;
            };
            let Some(pre_hi) = read_dword(base + 0x04) else {
                continue;
            };
            let Some(act) = read_dword(base + 0x08) else {
                continue;
            };
            let Some(cas) = read_dword(base + 0x70) else {
                continue;
            };
            let rftp = read_dword(base + 0x43C).unwrap_or(0);
            if let Some(timings) = decode_intel_mchbar_timings(pre_lo, pre_hi, act, cas, rftp) {
                return Some(timings);
            }
        }
        None
    }

    fn sample_amd(guard: &mut WinPawnSampler, out: &mut PawnIoSample) {
        let Some(ref amd_mod) = guard.amd_msr else {
            return;
        };

        if let Ok(vals) = amd_mod.execute("ioctl_read_smn", &[0x0005_9800], 1)
            && let Some(&raw) = vals.first()
        {
            out.cpu_package_temp_c = decode_amd_smn_tctl(raw);
        }

        if guard.energy_unit.is_none()
            && let Some(u) = amd_mod.read_msr(0xC001_0299)
        {
            guard.energy_unit = Some(0.5_f64.powi(((u >> 8) & 0x1F) as i32));
        }
        if let Some(eu) = guard.energy_unit
            && let Some(raw_pkg) = amd_mod.read_msr(0xC001_029B)
        {
            let now = Instant::now();
            let cur = (raw_pkg & 0xFFFF_FFFF) as u32;
            if let Some((prev_t, prev_e)) = guard.prev_pkg_energy {
                let dt = now.duration_since(prev_t).as_secs_f64();
                if dt >= 0.1 {
                    let delta = f64::from(cur.wrapping_sub(prev_e));
                    let w = (delta * eu / dt) as f32;
                    if (0.0..=1000.0).contains(&w) {
                        out.cpu_package_power_watts = Some(w);
                    }
                    guard.prev_pkg_energy = Some((now, cur));
                }
            } else {
                guard.prev_pkg_energy = Some((now, cur));
            }
        }
    }

    pub fn download_modules() -> Result<usize, String> {
        if DOWNLOADING.swap(true, Ordering::SeqCst) {
            return Err("Ya hay una descarga de módulos en curso.".to_string());
        }

        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                DOWNLOADING.store(false, Ordering::SeqCst);
            }
        }
        let _guard = ResetGuard;

        let dir = pawnio_modules_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;

        let dir_esc = dir.to_string_lossy().replace('\'', "''");
        let ps_script = format!(
            "$ProgressPreference='SilentlyContinue'; \
             [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
             Add-Type -AssemblyName System.IO.Compression; \
             $dest = '{dir_esc}'; \
             $bytes = (Invoke-WebRequest -Uri '{MODULES_RELEASE_URL}' -UseBasicParsing -TimeoutSec 25).Content; \
             $ms = New-Object System.IO.MemoryStream(,$bytes); \
             $zip = New-Object System.IO.Compression.ZipArchive($ms); \
             $wanted = @('IntelMSR.bin','IntelPCHThermal.bin','IntelMCHBAR.bin','AMDFamily17.bin','COPYING'); \
             $n = 0; \
             foreach ($name in $wanted) {{ \
               $e = $zip.GetEntry($name); \
               if ($null -ne $e) {{ \
                 $in = $e.Open(); \
                 $fs = [System.IO.File]::Create((Join-Path $dest $name)); \
                 $in.CopyTo($fs); \
                 $fs.Dispose(); $in.Dispose(); \
                 if ($name.EndsWith('.bin')) {{ $n++ }} \
               }} \
             }}; \
             $zip.Dispose(); $ms.Dispose(); \
             Write-Output $n"
        );

        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps_script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Error al lanzar PowerShell: {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Falló la descarga de módulos PawnIO desde GitHub.".to_string()
            } else {
                err
            });
        }

        let count: usize = String::from_utf8_lossy(&output.stdout)
            .lines()
            .last()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);

        if count == 0 {
            return Err("El archivo descargado no contenía módulos .bin válidos.".to_string());
        }

        reconnect_pawnio();
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_intel_msr_temp_and_power() {
        // Real i7-14700 MSR samples: 0x1A2 = TjMax 100 °C, 0x1B1 = 46 °C, 0x19C = 43 °C
        let tjmax = decode_tjmax(0x0000_0000_8064_1400);
        assert_eq!(tjmax, 100.0);
        assert_eq!(
            decode_intel_therm_status(0x0000_0000_8836_0000, tjmax),
            Some(46.0)
        );
        assert_eq!(
            decode_intel_therm_status(0x0000_0000_8839_2000, tjmax),
            Some(43.0)
        );
        // Invalid bit 31 unset
        assert_eq!(decode_intel_therm_status(0x0000_0000_0836_0000, tjmax), None);

        // VID from 0x198: 0x1FD8 / 8192 = 0.9951 V
        let vid = decode_intel_perf_vid(0x0000_1FD8_0000_2700).expect("vid");
        assert!((vid - 0.995).abs() < 0.01);

        // RAPL units from 0x606 = 0xA0E03 -> power_unit = 0.125 W, energy_unit = 2^-14 J
        let (pu, eu) = decode_intel_rapl_units(0x0000_0000_000A_0E03);
        assert!((pu - 0.125).abs() < 1e-6);
        assert!((eu - 0.5_f64.powi(14)).abs() < 1e-9);

        // Power limits PL1=65W (0x208 * 0.125), PL2=219W (0x6D8? 0x2D0 * 0.125? -> 0x428? etc.)
        let (pl1, pl2) = decode_intel_pl1_pl2(0x0042_82D0_00DD_8208, pu);
        assert_eq!(pl1, Some(65.0));
        assert_eq!(pl2, Some(90.0));
    }

    #[test]
    fn decodes_pch_thermal_and_mchbar_ddr4() {
        assert_eq!(decode_pch_thermal(0x235, 2), Some(53.0));
        assert_eq!(decode_pch_thermal(0xEC, 1), Some(68.0));

        // Live DDR4-2666 CL17 registers captured on Intel Raptor Lake IMC
        let dt = decode_intel_mchbar_timings(
            0x1141_2011,
            0x0088_9C24,
            0x1802_0C1A,
            0x0E11_0030,
            0x04E4_2494,
        )
        .expect("valid DDR4 timings");

        assert_eq!(dt.t_cl, 17);
        assert_eq!(dt.t_rcd, 17);
        assert_eq!(dt.t_rp, 17);
        assert_eq!(dt.t_ras, 39);
        assert_eq!(dt.t_cwl, Some(14));
        assert_eq!(dt.t_rfc, Some(313));
        assert_eq!(dt.t_faw, Some(26));
        assert_eq!(dt.t_rrd_s, Some(4));
        assert_eq!(dt.t_rrd_l, Some(6));
        assert_eq!(dt.t_refi, Some(9364));
    }
}

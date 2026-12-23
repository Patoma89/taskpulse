use std::collections::{HashSet, VecDeque};

use anyhow::{Context, Result};

use crate::{ProcessEntry, ProcessPriority};

/// Terminates the process with the given PID.
pub fn terminate_process(pid: u32) -> Result<()> {
    if pid == 0 || pid == 4 {
        anyhow::bail!("No se puede finalizar un proceso crítico del sistema (PID {pid}).");
    }
    if pid == std::process::id() {
        anyhow::bail!("No puedes finalizar la propia ventana desde esta acción.");
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };

        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, false, pid)
                .with_context(|| format!("No se pudo abrir el proceso {pid} (permisos insuficientes o ya finalizó)."))?;
            let result = TerminateProcess(handle, 1)
                .with_context(|| format!("No se pudo finalizar el proceso {pid}."));
            let _ = CloseHandle(handle);
            result?;
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        use sysinfo::{Pid, ProcessesToUpdate, System};
        let mut sys = System::new();
        let target = Pid::from_u32(pid);
        sys.refresh_processes(ProcessesToUpdate::Some(&[target]), true);
        let proc_ref = sys
            .process(target)
            .with_context(|| format!("No se encontró el proceso con PID {pid}."))?;
        if proc_ref.kill() {
            Ok(())
        } else {
            anyhow::bail!("El sistema rechazó finalizar el proceso {pid}.")
        }
    }
}

/// Sets the scheduling priority class of the process with the given PID.
pub fn set_process_priority(pid: u32, priority: ProcessPriority) -> Result<()> {
    if pid == 0 || pid == 4 {
        anyhow::bail!("No se puede cambiar la prioridad de un proceso crítico del sistema.");
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
            IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_SET_INFORMATION,
            SetPriorityClass,
        };

        let class = match priority {
            ProcessPriority::Idle => IDLE_PRIORITY_CLASS,
            ProcessPriority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            ProcessPriority::Normal => NORMAL_PRIORITY_CLASS,
            ProcessPriority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            ProcessPriority::High => HIGH_PRIORITY_CLASS,
        };

        unsafe {
            let handle = OpenProcess(PROCESS_SET_INFORMATION, false, pid).with_context(|| {
                format!("Sin permisos para modificar la prioridad del PID {pid}.")
            })?;
            let result = SetPriorityClass(handle, class).with_context(|| {
                format!("Windows rechazó cambiar la prioridad del PID {pid}.")
            });
            let _ = CloseHandle(handle);
            result?;
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (pid, priority);
        anyhow::bail!("El cambio de prioridad solo está disponible en Windows en esta versión.");
    }
}

/// Opens the containing folder and highlights the executable in Windows Explorer.
pub fn reveal_in_explorer(path: &str) -> Result<()> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        anyhow::bail!("No hay ruta de ejecutable disponible para abrir.");
    }

    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{trimmed}"))
            .spawn()
            .with_context(|| format!("No se pudo abrir el Explorador para '{trimmed}'."))?;
        Ok(())
    }

    #[cfg(not(windows))]
    {
        anyhow::bail!("Abrir ubicación solo está disponible en Windows en esta versión.");
    }
}

/// Terminates each PID in the provided slice, returning the number of processes terminated.
pub fn terminate_pids(pids: &[u32]) -> Result<usize> {
    let mut terminated = 0usize;
    let mut last_err: Option<anyhow::Error> = None;

    for &pid in pids {
        match terminate_process(pid) {
            Ok(()) => terminated += 1,
            Err(err) => last_err = Some(err),
        }
    }

    if terminated > 0 {
        Ok(terminated)
    } else if let Some(err) = last_err {
        Err(err)
    } else {
        anyhow::bail!("No había procesos válidos para finalizar.");
    }
}

/// Collects `root_pid` and all descendant processes via BFS and terminates children before parents.
pub fn terminate_process_tree(root_pid: u32, all_processes: &[ProcessEntry]) -> Result<usize> {
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    let mut ordered = Vec::new();

    seen.insert(root_pid);
    queue.push_back(root_pid);

    while let Some(curr) = queue.pop_front() {
        ordered.push(curr);
        for proc_entry in all_processes {
            if proc_entry.parent_pid == Some(curr) && seen.insert(proc_entry.pid) {
                queue.push_back(proc_entry.pid);
            }
        }
    }

    ordered.reverse();
    terminate_pids(&ordered)
}

/// Suspends or resumes all threads belonging to `pid` using clean-room Win32 ToolHelp APIs.
pub fn set_process_suspended(pid: u32, suspend: bool) -> Result<()> {
    if pid == 0 || pid == 4 {
        anyhow::bail!("No se puede suspender un proceso crítico del sistema (PID {pid}).");
    }
    if pid == std::process::id() {
        anyhow::bail!("No puedes suspender la propia ventana.");
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        };
        use windows::Win32::System::Threading::{
            OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME,
        };

        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).with_context(|| {
                "No se pudo enumerar los subprocesos del sistema.".to_string()
            })?;

            let mut te = THREADENTRY32 {
                dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };

            let mut touched = 0usize;
            if Thread32First(snapshot, &mut te).is_ok() {
                loop {
                    if te.th32OwnerProcessID == pid
                        && let Ok(th) = OpenThread(THREAD_SUSPEND_RESUME, false, te.th32ThreadID)
                    {
                        let prev = if suspend {
                            SuspendThread(th)
                        } else {
                            ResumeThread(th)
                        };
                        if prev != u32::MAX {
                            touched += 1;
                        }
                        let _ = CloseHandle(th);
                    }
                    te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
                    if Thread32Next(snapshot, &mut te).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);

            if touched == 0 {
                anyhow::bail!(
                    "Sin permisos o sin subprocesos accesibles para {} el PID {pid}.",
                    if suspend { "suspender" } else { "reanudar" }
                );
            }
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (pid, suspend);
        anyhow::bail!("No soportado en esta plataforma.");
    }
}

/// Toggles Windows 11 Efficiency Mode (EcoQoS power throttling + low base priority) for `pid`.
pub fn set_efficiency_mode(pid: u32, enabled: bool) -> Result<()> {
    if pid == 0 || pid == 4 {
        anyhow::bail!("No se puede aplicar modo de eficiencia a un proceso crítico (PID {pid}).");
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess,
            PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION, ProcessPowerThrottling,
            SetPriorityClass, SetProcessInformation,
        };

        unsafe {
            let handle = OpenProcess(PROCESS_SET_INFORMATION, false, pid).with_context(|| {
                format!("Sin permisos para configurar el modo de eficiencia del PID {pid}.")
            })?;

            let state = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: if enabled {
                    PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                } else {
                    0
                },
            };

            let info_res = SetProcessInformation(
                handle,
                ProcessPowerThrottling,
                (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
            .with_context(|| format!("Windows rechazó cambiar EcoQoS para el PID {pid}."));

            let prio_res = SetPriorityClass(
                handle,
                if enabled {
                    IDLE_PRIORITY_CLASS
                } else {
                    NORMAL_PRIORITY_CLASS
                },
            )
            .with_context(|| format!("Windows rechazó ajustar la prioridad del PID {pid}."));

            let _ = CloseHandle(handle);
            info_res?;
            prio_res?;
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (pid, enabled);
        anyhow::bail!("El modo de eficiencia solo está disponible en Windows.");
    }
}

/// Returns `true` if RustyTasks is currently running with elevated (Administrator) privileges.
pub fn is_process_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Security::{
            GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        unsafe {
            let mut token = windows::Win32::Foundation::HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elev = TOKEN_ELEVATION::default();
            let mut ret = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elev as *mut TOKEN_ELEVATION).cast()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && elev.TokenIsElevated != 0
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Prompts UAC to launch an elevated instance of RustyTasks (`ShellExecuteW("runas")`).
pub fn relaunch_as_admin() -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::PCWSTR;

        let exe = std::env::current_exe()
            .context("No se pudo localizar el ejecutable de RustyTasks.")?;
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let hinst = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (hinst.0 as isize) <= 32 {
            anyhow::bail!("No se concedió la elevación o Windows canceló el aviso de UAC.");
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        anyhow::bail!("La elevación UAC solo está disponible en Windows.");
    }
}

/// Checks whether RustyTasks is registered to launch automatically in `HKCU\...\Run`.
pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
            RegQueryValueExW,
        };
        use windows::core::PCWSTR;

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let value: Vec<u16> = "RustyTasks\0".encode_utf16().collect();
        let mut hkey = windows::Win32::System::Registry::HKEY::default();

        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let mut val_type = REG_VALUE_TYPE::default();
            let mut size = 0u32;
            let exists = RegQueryValueExW(
                hkey,
                PCWSTR(value.as_ptr()),
                None,
                Some(&mut val_type),
                None,
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            exists
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Registers or removes RustyTasks in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn set_autostart_enabled(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
            RegSetValueExW,
        };
        use windows::core::PCWSTR;

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let value: Vec<u16> = "RustyTasks\0".encode_utf16().collect();
        let mut hkey = windows::Win32::System::Registry::HKEY::default();

        unsafe {
            let open_res = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            );
            if open_res.is_err() {
                anyhow::bail!("No se pudo abrir la clave Run del registro del usuario.");
            }

            let op_res = if enabled {
                let exe = std::env::current_exe()
                    .context("No se pudo localizar el ejecutable actual.")?;
                let cmd = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr().cast::<u8>(),
                    wide.len() * std::mem::size_of::<u16>(),
                );
                let res = RegSetValueExW(hkey, PCWSTR(value.as_ptr()), Some(0), REG_SZ, Some(bytes));
                if res.is_err() {
                    Err(anyhow::anyhow!("No se pudo escribir la entrada de inicio automático."))
                } else {
                    Ok(())
                }
            } else {
                let res = RegDeleteValueW(hkey, PCWSTR(value.as_ptr()));
                if res.is_err() {
                    Err(anyhow::anyhow!("No había una entrada de inicio activa para quitar."))
                } else {
                    Ok(())
                }
            };

            let _ = RegCloseKey(hkey);
            op_res
        }
    }

    #[cfg(not(windows))]
    {
        let _ = enabled;
        anyhow::bail!("El inicio automático solo está soportado en Windows.");
    }
}

/// Opens a web URL cleanly using Windows Shell (`ShellExecuteW("open")`).
pub fn open_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        anyhow::bail!("URL inválida: solo se permiten enlaces HTTP/HTTPS.");
    }

    #[cfg(windows)]
    {
        let wide_verb: Vec<u16> = "open\0".encode_utf16().collect();
        let wide_url: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let hinst = unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(
                None,
                windows::core::PCWSTR(wide_verb.as_ptr()),
                windows::core::PCWSTR(wide_url.as_ptr()),
                windows::core::PCWSTR::null(),
                windows::core::PCWSTR::null(),
                windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
            )
        };
        if (hinst.0 as isize) <= 32 {
            anyhow::bail!("Windows no pudo abrir '{trimmed}'.");
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = trimmed;
        anyhow::bail!("Abrir enlaces externos solo está soportado en Windows.");
    }
}

/// Launches the built-in Windows Task Manager temporarily.
pub fn open_windows_task_manager() -> Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("taskmgr.exe")
            .spawn()
            .context("No se pudo iniciar el Administrador de tareas de Windows.")?;
        Ok(())
    }

    #[cfg(not(windows))]
    {
        anyhow::bail!("Solo disponible en Windows.");
    }
}

const IFEO_TASKMGR_SUBKEY: &str =
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\taskmgr.exe\0";

/// Checks whether Windows Task Manager (`taskmgr.exe`) is redirected via IFEO `Debugger`.
pub fn is_taskmgr_replaced() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{
            HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
            RegQueryValueExW,
        };
        use windows::core::PCWSTR;

        let subkey: Vec<u16> = IFEO_TASKMGR_SUBKEY.encode_utf16().collect();
        let value: Vec<u16> = "Debugger\0".encode_utf16().collect();
        let mut hkey = windows::Win32::System::Registry::HKEY::default();

        unsafe {
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let mut val_type = REG_VALUE_TYPE::default();
            let mut size = 0u32;
            let exists = RegQueryValueExW(
                hkey,
                PCWSTR(value.as_ptr()),
                None,
                Some(&mut val_type),
                None,
                Some(&mut size),
            )
            .is_ok()
                && size > 2;
            let _ = RegCloseKey(hkey);
            exists
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Replaces Windows Task Manager (`Ctrl+Shift+Esc`) with TaskPulse via IFEO `Debugger`, or restores it.
pub fn set_taskmgr_replaced(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{
            HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
        };
        use windows::core::PCWSTR;

        let subkey: Vec<u16> = IFEO_TASKMGR_SUBKEY.encode_utf16().collect();
        let value: Vec<u16> = "Debugger\0".encode_utf16().collect();
        let mut hkey = windows::Win32::System::Registry::HKEY::default();

        unsafe {
            if enabled {
                let open_res = RegCreateKeyExW(
                    HKEY_LOCAL_MACHINE,
                    PCWSTR(subkey.as_ptr()),
                    Some(0),
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    None,
                    &mut hkey,
                    None,
                );
                if open_res.is_err() {
                    anyhow::bail!(
                        "Se requieren permisos de Administrador para sustituir al Administrador de tareas."
                    );
                }
                let exe = std::env::current_exe()
                    .context("No se pudo localizar el ejecutable de TaskPulse.")?;
                let cmd = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr().cast::<u8>(),
                    wide.len() * std::mem::size_of::<u16>(),
                );
                let res = RegSetValueExW(hkey, PCWSTR(value.as_ptr()), Some(0), REG_SZ, Some(bytes));
                let _ = RegCloseKey(hkey);
                if res.is_err() {
                    Err(anyhow::anyhow!(
                        "Windows rechazó escribir la clave de sustitución (ejecuta como Administrador)."
                    ))
                } else {
                    Ok(())
                }
            } else {
                let open_res = RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    PCWSTR(subkey.as_ptr()),
                    Some(0),
                    KEY_SET_VALUE,
                    &mut hkey,
                );
                if open_res.is_err() {
                    return Ok(());
                }
                let res = RegDeleteValueW(hkey, PCWSTR(value.as_ptr()));
                let _ = RegCloseKey(hkey);
                if res.is_err() {
                    Err(anyhow::anyhow!(
                        "Se requieren permisos de Administrador para restaurar el Administrador de tareas."
                    ))
                } else {
                    Ok(())
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = enabled;
        anyhow::bail!("Solo disponible en Windows.");
    }
}

/// Windows power scheme preset exposed in the Glass Command Center.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PowerPlanPreset {
    PowerSaver,
    Balanced,
    HighPerformance,
    Custom,
}

impl PowerPlanPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::PowerSaver => "Ahorro",
            Self::Balanced => "Equilibrado",
            Self::HighPerformance => "Alto rendimiento",
            Self::Custom => "Personalizado",
        }
    }
}

#[cfg(windows)]
fn power_plan_guid(plan: PowerPlanPreset) -> Option<windows::core::GUID> {
    use windows::core::GUID;
    match plan {
        PowerPlanPreset::PowerSaver => Some(GUID::from_values(
            0xa1841308,
            0x3541,
            0x4fab,
            [0xbc, 0x81, 0xf7, 0x15, 0x56, 0xf2, 0x0b, 0x4a],
        )),
        PowerPlanPreset::Balanced => Some(GUID::from_values(
            0x381b4222,
            0xf694,
            0x41f0,
            [0x96, 0x85, 0xff, 0x5b, 0xb2, 0x60, 0xdf, 0x2e],
        )),
        PowerPlanPreset::HighPerformance => Some(GUID::from_values(
            0x8c5e7fda,
            0xe8bf,
            0x4a96,
            [0x9a, 0x85, 0xa6, 0xe2, 0x3a, 0x8c, 0x63, 0x5c],
        )),
        PowerPlanPreset::Custom => None,
    }
}

/// Returns the currently active Windows power scheme preset.
pub fn get_active_power_plan() -> PowerPlanPreset {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HLOCAL, LocalFree};
        use windows::Win32::System::Power::PowerGetActiveScheme;
        use windows::core::GUID;

        unsafe {
            let mut guid_ptr: *mut GUID = std::ptr::null_mut();
            let err = PowerGetActiveScheme(None, &mut guid_ptr);
            if err.0 != 0 || guid_ptr.is_null() {
                return PowerPlanPreset::Custom;
            }
            let active = *guid_ptr;
            let _ = LocalFree(Some(HLOCAL(guid_ptr.cast())));

            if Some(active) == power_plan_guid(PowerPlanPreset::PowerSaver) {
                PowerPlanPreset::PowerSaver
            } else if Some(active) == power_plan_guid(PowerPlanPreset::Balanced) {
                PowerPlanPreset::Balanced
            } else if Some(active) == power_plan_guid(PowerPlanPreset::HighPerformance) {
                PowerPlanPreset::HighPerformance
            } else {
                PowerPlanPreset::Custom
            }
        }
    }

    #[cfg(not(windows))]
    {
        PowerPlanPreset::Custom
    }
}

/// Switches the active Windows power scheme to a standard preset.
pub fn set_active_power_plan(plan: PowerPlanPreset) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::PowerSetActiveScheme;

        let guid = power_plan_guid(plan)
            .ok_or_else(|| anyhow::anyhow!("Selecciona un plan de energía estándar."))?;
        let err = unsafe { PowerSetActiveScheme(None, Some(&guid)) };
        if err.0 == 0 {
            Ok(())
        } else {
            anyhow::bail!(
                "No se pudo activar el plan {} (código {}).",
                plan.label(),
                err.0
            )
        }
    }

    #[cfg(not(windows))]
    {
        let _ = plan;
        anyhow::bail!("Solo disponible en Windows.");
    }
}

/// Trims working sets of accessible processes and returns `(trimmed_count, reclaimed_bytes)`.
pub fn trim_process_working_sets() -> Result<(usize, u64)> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32EnumProcesses};
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };

        let avail_phys = || -> u64 {
            let mut status = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            unsafe {
                if GlobalMemoryStatusEx(&mut status).is_ok() {
                    status.ullAvailPhys
                } else {
                    0
                }
            }
        };

        let before = avail_phys();
        let mut pids = vec![0u32; 4096];
        let mut bytes_returned = 0u32;
        unsafe {
            let ok = K32EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * std::mem::size_of::<u32>()) as u32,
                &mut bytes_returned,
            );
            if !ok.as_bool() {
                anyhow::bail!("No se pudo enumerar procesos para liberar memoria.");
            }
        }
        let count = (bytes_returned as usize / std::mem::size_of::<u32>()).min(pids.len());
        let mut trimmed = 0usize;

        for &pid in &pids[..count] {
            if pid == 0 || pid == 4 {
                continue;
            }
            unsafe {
                if let Ok(handle) = OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    pid,
                ) {
                    if K32EmptyWorkingSet(handle).as_bool() {
                        trimmed += 1;
                    }
                    let _ = CloseHandle(handle);
                }
            }
        }

        let after = avail_phys();
        let reclaimed = after.saturating_sub(before);
        Ok((trimmed, reclaimed))
    }

    #[cfg(not(windows))]
    {
        anyhow::bail!("Solo disponible en Windows.");
    }
}

/// Reads `(process_affinity_mask, system_affinity_mask)` for a given PID.
pub fn get_process_affinity(pid: u32) -> Result<(usize, usize)> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            GetProcessAffinityMask, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                .with_context(|| format!("No se pudo consultar afinidad del PID {pid}."))?;
            let mut proc_mask = 0usize;
            let mut sys_mask = 0usize;
            let res = GetProcessAffinityMask(handle, &mut proc_mask, &mut sys_mask)
                .with_context(|| format!("GetProcessAffinityMask falló para PID {pid}."));
            let _ = CloseHandle(handle);
            res?;
            Ok((proc_mask, sys_mask))
        }
    }

    #[cfg(not(windows))]
    {
        let _ = pid;
        anyhow::bail!("Solo disponible en Windows.");
    }
}

/// Updates the CPU affinity bitmask for a given PID.
pub fn set_process_affinity(pid: u32, mask: usize) -> Result<()> {
    if pid == 0 || pid == 4 {
        anyhow::bail!("No se puede cambiar la afinidad de un proceso crítico (PID {pid}).");
    }
    if mask == 0 {
        anyhow::bail!("Debes dejar al menos un núcleo de CPU habilitado.");
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_INFORMATION, SetProcessAffinityMask,
        };

        unsafe {
            let handle = OpenProcess(PROCESS_SET_INFORMATION, false, pid)
                .with_context(|| format!("Sin permisos para cambiar afinidad del PID {pid}."))?;
            let res = SetProcessAffinityMask(handle, mask)
                .with_context(|| format!("Windows rechazó aplicar la afinidad al PID {pid}."));
            let _ = CloseHandle(handle);
            res?;
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (pid, mask);
        anyhow::bail!("Solo disponible en Windows.");
    }
}

/// Exports a diagnostics report (`JSON` or `CSV`) into `%LOCALAPPDATA%\RustyTasks\reports\`.
pub fn export_diagnostics_report(
    snapshot: &crate::SystemSnapshot,
    as_csv: bool,
) -> Result<std::path::PathBuf> {
    let base_dir = crate::settings::settings_path()
        .parent()
        .map(|p| p.join("reports"))
        .unwrap_or_else(|| std::path::PathBuf::from("reports"));
    std::fs::create_dir_all(&base_dir)
        .with_context(|| format!("No se pudo crear {}", base_dir.display()))?;

    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ext = if as_csv { "csv" } else { "json" };
    let path = base_dir.join(format!("taskpulse-diagnostics-{epoch}.{ext}"));

    let payload = if as_csv {
        let mut csv = String::from(
            "pid,parent_pid,name,cpu_percent,memory_bytes,disk_read_bytes,disk_write_bytes,status,run_time_secs,exe_path\n",
        );
        for proc_entry in &snapshot.processes {
            let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
            csv.push_str(&format!(
                "{},{},{},{:.2},{},{},{},{},{},{}\n",
                proc_entry.pid,
                proc_entry
                    .parent_pid
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                esc(&proc_entry.name),
                proc_entry.cpu_percent,
                proc_entry.memory_bytes,
                proc_entry.disk_read_bytes,
                proc_entry.disk_write_bytes,
                esc(&proc_entry.status),
                proc_entry.run_time_secs,
                esc(proc_entry.exe_path.as_deref().unwrap_or("")),
            ));
        }
        csv
    } else {
        serde_json::to_string_pretty(snapshot)
            .context("No se pudo serializar el diagnóstico en JSON.")?
    };

    std::fs::write(&path, payload)
        .with_context(|| format!("No se pudo escribir {}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_affinity_is_nonzero() {
        #[cfg(windows)]
        {
            let (proc_mask, sys_mask) =
                get_process_affinity(std::process::id()).expect("affinity query should succeed");
            assert_ne!(proc_mask, 0);
            assert_ne!(sys_mask, 0);
        }
    }

    #[test]
    fn get_active_power_plan_runs_cleanly() {
        let plan = get_active_power_plan();
        assert!(!plan.label().is_empty());
    }

    #[test]
    fn export_diagnostics_report_writes_json_and_csv() {
        let mut mon = crate::SystemMonitor::new(10);
        let snap = mon.sample();
        let json_path = export_diagnostics_report(&snap, false).expect("json export");
        let csv_path = export_diagnostics_report(&snap, true).expect("csv export");

        let json_raw = std::fs::read_to_string(&json_path).expect("read json");
        let parsed: serde_json::Value = serde_json::from_str(&json_raw).expect("valid json");
        assert!(parsed.get("processes").is_some());

        let csv_raw = std::fs::read_to_string(&csv_path).expect("read csv");
        assert!(csv_raw.starts_with("pid,parent_pid,name,"));

        let _ = std::fs::remove_file(&json_path);
        let _ = std::fs::remove_file(&csv_path);
    }
}

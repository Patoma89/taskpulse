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
            let op_res = if enabled {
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
            };
            op_res
        }
    }

    #[cfg(not(windows))]
    {
        let _ = enabled;
        anyhow::bail!("Solo disponible en Windows.");
    }
}

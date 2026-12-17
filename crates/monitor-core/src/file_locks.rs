use anyhow::Result;

use crate::FileLocker;

/// Uses the Windows Restart Manager API to identify processes currently locking `path`.
pub fn find_file_lockers(path: &str) -> Result<Vec<FileLocker>> {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        anyhow::bail!("Ingresa una ruta de archivo válida.");
    }

    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::{ERROR_MORE_DATA, NO_ERROR};
        use windows::Win32::System::RestartManager::{
            CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
            RmStartSession,
        };
        use windows::core::{PCWSTR, PWSTR};

        struct SessionGuard(u32);
        impl Drop for SessionGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = RmEndSession(self.0);
                }
            }
        }

        let mut session: u32 = 0;
        let mut session_key = vec![0u16; (CCH_RM_SESSION_KEY + 1) as usize];

        let start_err = unsafe {
            RmStartSession(&mut session, Some(0), PWSTR(session_key.as_mut_ptr()))
        };
        if start_err != NO_ERROR {
            anyhow::bail!(
                "No se pudo iniciar la sesión de Restart Manager (código {}).",
                start_err.0
            );
        }
        let _guard = SessionGuard(session);

        let wide_path: Vec<u16> = OsStr::new(trimmed)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let files = [PCWSTR(wide_path.as_ptr())];

        let reg_err = unsafe { RmRegisterResources(session, Some(&files), None, None) };
        if reg_err != NO_ERROR {
            anyhow::bail!(
                "No se pudo registrar el archivo en Restart Manager (código {}).",
                reg_err.0
            );
        }

        let mut needed: u32 = 0;
        let mut count: u32 = 0;
        let mut reboot_reasons: u32 = 0;

        let first_err = unsafe {
            RmGetList(
                session,
                &mut needed,
                &mut count,
                None,
                &mut reboot_reasons,
            )
        };

        if first_err == NO_ERROR || needed == 0 {
            return Ok(Vec::new());
        }
        if first_err != ERROR_MORE_DATA {
            anyhow::bail!(
                "No se pudo consultar los bloqueos del archivo (código {}).",
                first_err.0
            );
        }

        let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
        count = needed;

        let second_err = unsafe {
            RmGetList(
                session,
                &mut needed,
                &mut count,
                Some(infos.as_mut_ptr()),
                &mut reboot_reasons,
            )
        };

        if second_err != NO_ERROR && second_err != ERROR_MORE_DATA {
            anyhow::bail!(
                "Error al leer la lista de procesos bloqueando el archivo (código {}).",
                second_err.0
            );
        }

        let valid_count = (count as usize).min(infos.len());
        let lockers = infos[..valid_count]
            .iter()
            .map(|info| {
                let app_name = utf16_slice_to_string(&info.strAppName);
                let svc = utf16_slice_to_string(&info.strServiceShortName);
                FileLocker {
                    pid: info.Process.dwProcessId,
                    app_name: if app_name.is_empty() {
                        format!("PID {}", info.Process.dwProcessId)
                    } else {
                        app_name
                    },
                    service_name: (!svc.is_empty()).then_some(svc),
                    app_type: format_rm_app_type(info.ApplicationType.0),
                }
            })
            .collect();

        Ok(lockers)
    }

    #[cfg(not(windows))]
    {
        let _ = trimmed;
        Ok(Vec::new())
    }
}

#[cfg(windows)]
fn utf16_slice_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

#[cfg(windows)]
fn format_rm_app_type(kind: i32) -> String {
    match kind {
        1 => "Aplicación con ventana",
        2 => "Aplicación",
        3 => "Servicio",
        4 => "Explorador",
        5 => "Consola",
        1000 => "Crítico del sistema",
        _ => "Desconocido",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_path_returns_error() {
        assert!(find_file_lockers("   ").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn detect_current_executable_or_non_locked_temp_file() {
        let temp_file = std::env::temp_dir().join(format!("rustytasks_lock_test_{}.tmp", std::process::id()));
        std::fs::write(&temp_file, b"ok").unwrap();
        let res = find_file_lockers(&temp_file.to_string_lossy());
        let _ = std::fs::remove_file(&temp_file);
        assert!(res.is_ok());
        assert!(res.unwrap().is_empty());
    }
}

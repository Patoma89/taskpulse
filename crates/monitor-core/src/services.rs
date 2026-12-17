use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Windows service status entry discovered via Service Control Manager.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceEntry {
    pub name: String,
    pub display_name: String,
    pub pid: Option<u32>,
    pub state: String,
    pub is_running: bool,
    pub start_type: String,
    pub is_delayed_auto: bool,
    pub binary_path: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceStartMode {
    Automatic,
    AutomaticDelayed,
    Manual,
    Disabled,
}

impl ServiceStartMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automático",
            Self::AutomaticDelayed => "Automático (inicio retrasado)",
            Self::Manual => "Manual",
            Self::Disabled => "Deshabilitado",
        }
    }
}

/// Lists Win32 services on the local machine.
pub fn list_services() -> Vec<ServiceEntry> {
    #[cfg(windows)]
    {
        list_windows_services()
    }

    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn start_service(name: &str) -> Result<()> {
    #[cfg(windows)]
    {
        control_windows_service(name, ServiceOp::Start)
    }

    #[cfg(not(windows))]
    {
        let _ = name;
        anyhow::bail!("La gestión de servicios solo está disponible en Windows.");
    }
}

pub fn stop_service(name: &str) -> Result<()> {
    #[cfg(windows)]
    {
        control_windows_service(name, ServiceOp::Stop)
    }

    #[cfg(not(windows))]
    {
        let _ = name;
        anyhow::bail!("La gestión de servicios solo está disponible en Windows.");
    }
}

pub fn restart_service(name: &str) -> Result<()> {
    #[cfg(windows)]
    {
        let _ = control_windows_service(name, ServiceOp::Stop);
        std::thread::sleep(std::time::Duration::from_millis(350));
        control_windows_service(name, ServiceOp::Start)
    }

    #[cfg(not(windows))]
    {
        let _ = name;
        anyhow::bail!("La gestión de servicios solo está disponible en Windows.");
    }
}

pub fn set_service_start_mode(name: &str, mode: ServiceStartMode) -> Result<()> {
    #[cfg(windows)]
    {
        set_windows_service_start_mode(name, mode)
    }

    #[cfg(not(windows))]
    {
        let _ = (name, mode);
        anyhow::bail!("La gestión de servicios solo está disponible en Windows.");
    }
}

pub fn delete_service(name: &str) -> Result<()> {
    #[cfg(windows)]
    {
        delete_windows_service(name)
    }

    #[cfg(not(windows))]
    {
        let _ = name;
        anyhow::bail!("La gestión de servicios solo está disponible en Windows.");
    }
}

/// Extracts a clean executable path from a Windows service `lpBinaryPathName` command string.
pub fn extract_service_exe_path(raw: &str) -> Option<String> {
    let mut trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let candidate = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").trim().to_string()
    } else {
        // Trim arguments after `.exe` if unquoted path has spaces or parameters.
        let lower = trimmed.to_ascii_lowercase();
        if let Some(pos) = lower.find(".exe") {
            let end = pos + 4;
            let after = trimmed[end..].chars().next();
            if after.is_none() || after.is_some_and(char::is_whitespace) {
                trimmed[..end].trim().to_string()
            } else {
                trimmed.split_whitespace().next().unwrap_or("").to_string()
            }
        } else {
            trimmed.split_whitespace().next().unwrap_or("").to_string()
        }
    };

    trimmed = candidate.trim();
    if trimmed.is_empty() {
        return None;
    }

    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let mut expanded = trimmed.to_string();
    for env_tag in ["%SystemRoot%", "%systemroot%", "%windir%", "%WinDir%"] {
        if expanded.starts_with(env_tag) {
            expanded = expanded.replacen(env_tag, &sys_root, 1);
            break;
        }
    }
    if expanded.starts_with(r"\SystemRoot\") {
        expanded = format!(r"{sys_root}\{}", &expanded[r"\SystemRoot\".len()..]);
    }

    Some(expanded)
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum ServiceOp {
    Start,
    Stop,
}

#[cfg(windows)]
struct ScGuard(windows::Win32::System::Services::SC_HANDLE);

#[cfg(windows)]
impl Drop for ScGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::System::Services::CloseServiceHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
unsafe fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.0.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr.0, len))
    }
}

#[cfg(windows)]
fn list_windows_services() -> Vec<ServiceEntry> {
    use windows::Win32::System::Services::{
        ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
        QUERY_SERVICE_CONFIGW, QueryServiceConfig2W, QueryServiceConfigW, SC_ENUM_PROCESS_INFO,
        SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_BOOT_START,
        SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_CONFIG_DESCRIPTION,
        SERVICE_DELAYED_AUTO_START_INFO, SERVICE_DEMAND_START, SERVICE_DESCRIPTIONW,
        SERVICE_DISABLED, SERVICE_QUERY_CONFIG, SERVICE_RUNNING, SERVICE_STATE_ALL,
        SERVICE_SYSTEM_START, SERVICE_WIN32,
    };
    use windows::core::PCWSTR;

    let Ok(scm) = (unsafe {
        OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_ENUMERATE_SERVICE,
        )
    }) else {
        return Vec::new();
    };
    let _scm_guard = ScGuard(scm);

    let mut bytes_needed = 0u32;
    let mut count = 0u32;
    let _ = unsafe {
        EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            None,
            &mut bytes_needed,
            &mut count,
            None,
            PCWSTR::null(),
        )
    };
    if bytes_needed == 0 {
        return Vec::new();
    }

    let mut buffer = vec![0u8; bytes_needed as usize];
    if unsafe {
        EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(&mut buffer),
            &mut bytes_needed,
            &mut count,
            None,
            PCWSTR::null(),
        )
    }
    .is_err()
    {
        return Vec::new();
    }

    let entries = unsafe {
        std::slice::from_raw_parts(
            buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
            count as usize,
        )
    };

    let mut cfg_buf = vec![0u8; 4096];
    let mut desc_buf = vec![0u8; 4096];
    let mut delay_buf = vec![0u8; std::mem::size_of::<SERVICE_DELAYED_AUTO_START_INFO>()];
    let mut out = Vec::with_capacity(entries.len());

    for item in entries {
        let name = unsafe { pwstr_to_string(item.lpServiceName) };
        let display_name = unsafe { pwstr_to_string(item.lpDisplayName) };
        let state_raw = item.ServiceStatusProcess.dwCurrentState;
        let is_running = state_raw == SERVICE_RUNNING;
        let state = match state_raw.0 {
            1 => "Detenido",
            2 => "Iniciando",
            3 => "Deteniendo",
            4 => "En ejecución",
            5 => "Reanudando",
            6 => "Pausando",
            7 => "Pausado",
            _ => "Desconocido",
        }
        .to_string();
        let pid = if item.ServiceStatusProcess.dwProcessId > 0 {
            Some(item.ServiceStatusProcess.dwProcessId)
        } else {
            None
        };

        let mut start_type = "Manual".to_string();
        let mut is_delayed_auto = false;
        let mut binary_path = None;
        let mut description = String::new();

        if !item.lpServiceName.is_null() {
            if let Ok(svc) =
                unsafe { OpenServiceW(scm, PCWSTR(item.lpServiceName.0), SERVICE_QUERY_CONFIG) }
            {
                let _svc_guard = ScGuard(svc);
                let mut needed = 0u32;
                if unsafe {
                    QueryServiceConfigW(
                        svc,
                        Some(cfg_buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
                        cfg_buf.len() as u32,
                        &mut needed,
                    )
                }
                .is_ok()
                {
                    let cfg = unsafe { &*(cfg_buf.as_ptr() as *const QUERY_SERVICE_CONFIGW) };
                    let raw_bin = unsafe { pwstr_to_string(cfg.lpBinaryPathName) };
                    binary_path = extract_service_exe_path(&raw_bin);
                    start_type = match cfg.dwStartType {
                        SERVICE_AUTO_START => {
                            let mut d_needed = 0u32;
                            if unsafe {
                                QueryServiceConfig2W(
                                    svc,
                                    SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                                    Some(&mut delay_buf),
                                    &mut d_needed,
                                )
                            }
                            .is_ok()
                                && delay_buf.len()
                                    >= std::mem::size_of::<SERVICE_DELAYED_AUTO_START_INFO>()
                            {
                                let d_info = unsafe {
                                    &*(delay_buf.as_ptr() as *const SERVICE_DELAYED_AUTO_START_INFO)
                                };
                                if d_info.fDelayedAutostart.as_bool() {
                                    is_delayed_auto = true;
                                }
                            }
                            if is_delayed_auto {
                                "Automático (inicio retrasado)"
                            } else {
                                "Automático"
                            }
                        }
                        SERVICE_DEMAND_START => "Manual",
                        SERVICE_DISABLED => "Deshabilitado",
                        SERVICE_BOOT_START | SERVICE_SYSTEM_START => "Sistema",
                        _ => "Manual",
                    }
                    .to_string();
                }

                let mut desc_needed = 0u32;
                if unsafe {
                    QueryServiceConfig2W(
                        svc,
                        SERVICE_CONFIG_DESCRIPTION,
                        Some(&mut desc_buf),
                        &mut desc_needed,
                    )
                }
                .is_ok()
                    && desc_buf.len() >= std::mem::size_of::<SERVICE_DESCRIPTIONW>()
                {
                    let desc_ptr = unsafe { &*(desc_buf.as_ptr() as *const SERVICE_DESCRIPTIONW) };
                    description = unsafe { pwstr_to_string(desc_ptr.lpDescription) };
                }
            }
        }

        out.push(ServiceEntry {
            name,
            display_name,
            pid,
            state,
            is_running,
            start_type,
            is_delayed_auto,
            binary_path,
            description,
        });
    }

    out.sort_by(|a, b| {
        a.display_name
            .to_lowercase()
            .cmp(&b.display_name.to_lowercase())
    });
    out
}

#[cfg(windows)]
fn control_windows_service(name: &str, op: ServiceOp) -> Result<()> {
    use anyhow::Context;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Services::{
        ControlService, OpenSCManagerW, OpenServiceW, SC_MANAGER_ENUMERATE_SERVICE,
        SERVICE_CONTROL_STOP, SERVICE_START, SERVICE_STATUS, SERVICE_STOP, StartServiceW,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = OsStr::new(name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let scm = unsafe {
        OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_ENUMERATE_SERVICE,
        )
    }
    .context("No se pudo abrir el Administrador de servicios de Windows.")?;
    let _scm_guard = ScGuard(scm);

    let access = match op {
        ServiceOp::Start => SERVICE_START,
        ServiceOp::Stop => SERVICE_STOP,
    };
    let svc = unsafe { OpenServiceW(scm, PCWSTR(wide.as_ptr()), access) }.with_context(|| {
        format!("Sin permisos para controlar '{name}' (ejecuta RustyTasks como Administrador).")
    })?;
    let _svc_guard = ScGuard(svc);

    match op {
        ServiceOp::Start => unsafe { StartServiceW(svc, None) }
            .with_context(|| format!("No se pudo iniciar el servicio '{name}'."))?,
        ServiceOp::Stop => {
            let mut status = SERVICE_STATUS::default();
            unsafe { ControlService(svc, SERVICE_CONTROL_STOP, &mut status) }
                .with_context(|| format!("No se pudo detener el servicio '{name}'."))?;
        }
    }

    Ok(())
}

#[cfg(windows)]
fn set_windows_service_start_mode(name: &str, mode: ServiceStartMode) -> Result<()> {
    use anyhow::Context;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Services::{
        ChangeServiceConfig2W, ChangeServiceConfigW, ENUM_SERVICE_TYPE, OpenSCManagerW,
        OpenServiceW, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG,
        SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_DELAYED_AUTO_START_INFO,
        SERVICE_DEMAND_START, SERVICE_DISABLED, SERVICE_ERROR, SERVICE_NO_CHANGE,
    };
    use windows::core::{BOOL, PCWSTR};

    let wide: Vec<u16> = OsStr::new(name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let scm = unsafe {
        OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_ENUMERATE_SERVICE,
        )
    }
    .context("No se pudo abrir el Administrador de servicios de Windows.")?;
    let _scm_guard = ScGuard(scm);

    let svc = unsafe { OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_CHANGE_CONFIG) }
        .with_context(|| {
            format!(
                "Sin permisos para cambiar el inicio de '{name}' (ejecuta RustyTasks como Administrador)."
            )
        })?;
    let _svc_guard = ScGuard(svc);

    let target_start = match mode {
        ServiceStartMode::Automatic | ServiceStartMode::AutomaticDelayed => SERVICE_AUTO_START,
        ServiceStartMode::Manual => SERVICE_DEMAND_START,
        ServiceStartMode::Disabled => SERVICE_DISABLED,
    };

    unsafe {
        ChangeServiceConfigW(
            svc,
            ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
            target_start,
            SERVICE_ERROR(SERVICE_NO_CHANGE),
            PCWSTR::null(),
            PCWSTR::null(),
            None,
            PCWSTR::null(),
            PCWSTR::null(),
            PCWSTR::null(),
            PCWSTR::null(),
        )
    }
    .with_context(|| format!("Windows rechazó cambiar el inicio de '{name}'."))?;

    if matches!(
        mode,
        ServiceStartMode::Automatic | ServiceStartMode::AutomaticDelayed
    ) {
        let info = SERVICE_DELAYED_AUTO_START_INFO {
            fDelayedAutostart: BOOL(if matches!(mode, ServiceStartMode::AutomaticDelayed) {
                1
            } else {
                0
            }),
        };
        unsafe {
            ChangeServiceConfig2W(
                svc,
                SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                Some((&info as *const SERVICE_DELAYED_AUTO_START_INFO).cast()),
            )
        }
        .with_context(|| format!("No se pudo configurar el inicio retrasado para '{name}'."))?;
    }

    Ok(())
}

#[cfg(windows)]
fn delete_windows_service(name: &str) -> Result<()> {
    use anyhow::Context;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Services::{
        DeleteService, OpenSCManagerW, OpenServiceW, SC_MANAGER_ENUMERATE_SERVICE,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = OsStr::new(name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let scm = unsafe {
        OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_ENUMERATE_SERVICE,
        )
    }
    .context("No se pudo abrir el Administrador de servicios de Windows.")?;
    let _scm_guard = ScGuard(scm);

    // STANDARD_RIGHTS_REQUIRED DELETE flag = 0x0001_0000
    let svc = unsafe { OpenServiceW(scm, PCWSTR(wide.as_ptr()), 0x0001_0000) }.with_context(|| {
        format!(
            "Sin permisos para eliminar '{name}' (ejecuta RustyTasks como Administrador)."
        )
    })?;
    let _svc_guard = ScGuard(svc);

    unsafe { DeleteService(svc) }
        .with_context(|| format!("No se pudo marcar el servicio '{name}' para eliminación."))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_services_runs_without_panicking() {
        let services = list_services();
        #[cfg(windows)]
        assert!(!services.is_empty());
        let _ = services;
    }

    #[test]
    fn extract_service_exe_path_parses_quoted_and_systemroot() {
        assert_eq!(
            extract_service_exe_path(r#""C:\Program Files\App\svc.exe" --arg 1"#).as_deref(),
            Some(r"C:\Program Files\App\svc.exe")
        );
        let parsed = extract_service_exe_path(r"%SystemRoot%\system32\svchost.exe -k netsvcs")
            .unwrap_or_default();
        assert!(parsed.to_ascii_lowercase().ends_with(r"\system32\svchost.exe"));
        assert_eq!(extract_service_exe_path("   "), None);
    }
}

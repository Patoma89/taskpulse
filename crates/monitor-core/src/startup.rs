use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Startup program entry discovered from Windows Run registry keys and Startup folders.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupEntry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub exe_path: Option<String>,
    pub location: String,
    pub enabled: bool,
    pub can_toggle: bool,
    pub approved_subkey: Option<String>,
    pub value_name: String,
}

pub fn list_startup_items() -> Vec<StartupEntry> {
    #[cfg(windows)]
    {
        list_windows_startup_items()
    }

    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn set_startup_enabled(entry: &StartupEntry, enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        set_windows_startup_enabled(entry, enabled)
    }

    #[cfg(not(windows))]
    {
        let _ = (entry, enabled);
        anyhow::bail!("La gestión de inicio solo está disponible en Windows.");
    }
}

#[cfg(windows)]
struct RegKeyGuard(windows::Win32::System::Registry::HKEY);

#[cfg(windows)]
impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::System::Registry::RegCloseKey(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn extract_exe_from_command(command: &str) -> Option<String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").trim()
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(".exe") {
        &trimmed[..idx + 4]
    } else {
        trimmed.split_whitespace().next().unwrap_or("")
    };
    let expanded = expand_env_vars(candidate);
    if std::path::Path::new(&expanded).exists() {
        Some(expanded)
    } else {
        None
    }
}

#[cfg(windows)]
fn expand_env_vars(input: &str) -> String {
    let mut result = input.to_string();
    for var in ["LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "SystemRoot", "WINDIR"] {
        if let Ok(val) = std::env::var(var) {
            let pattern = format!("%{var}%");
            if let Some(pos) = result.to_ascii_lowercase().find(&pattern.to_ascii_lowercase()) {
                result.replace_range(pos..pos + pattern.len(), &val);
            }
        }
    }
    result
}

#[cfg(windows)]
fn read_startup_approved_map(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
) -> std::collections::HashMap<String, bool> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
    use windows::Win32::System::Registry::{HKEY, KEY_READ, RegEnumValueW, RegOpenKeyExW};
    use windows::core::{PCWSTR, PWSTR};

    let mut map = std::collections::HashMap::new();
    let wide_sub: Vec<u16> = OsStr::new(subkey)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, PCWSTR(wide_sub.as_ptr()), None, KEY_READ, &mut hkey) }.is_err()
    {
        return map;
    }
    let _guard = RegKeyGuard(hkey);

    let mut index = 0u32;
    let mut name_buf = vec![0u16; 512];
    let mut data_buf = vec![0u8; 64];

    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut val_type = 0u32;
        let err = unsafe {
            RegEnumValueW(
                hkey,
                index,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                Some(&mut val_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if err == ERROR_NO_MORE_ITEMS {
            break;
        }
        index += 1;
        if err.is_ok() && data_len > 0 {
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            // Even first byte (0x02, 0x00) means enabled; odd (0x03, 0x01) means disabled.
            let enabled = (data_buf[0] & 0x01) == 0;
            map.insert(name, enabled);
        }
    }
    map
}

#[cfg(windows)]
fn list_windows_startup_items() -> Vec<StartupEntry> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ,
        RegEnumValueW, RegOpenKeyExW,
    };
    use windows::core::{PCWSTR, PWSTR};

    let mut items = Vec::new();
    let specs: &[(HKEY, &str, &str, bool, Option<&str>)] = &[
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Registro (usuario actual)",
            true,
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Registro (todos los usuarios)",
            false,
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            "Registro (todos los usuarios, 32 bits)",
            false,
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32"),
        ),
    ];

    for &(root, subkey, location, can_toggle, approved_key) in specs {
        let approved = approved_key
            .map(|k| read_startup_approved_map(root, k))
            .unwrap_or_default();

        let wide_sub: Vec<u16> = OsStr::new(subkey)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(root, PCWSTR(wide_sub.as_ptr()), None, KEY_READ, &mut hkey) }
            .is_err()
        {
            continue;
        }
        let _guard = RegKeyGuard(hkey);

        let mut index = 0u32;
        let mut name_buf = vec![0u16; 512];
        let mut data_buf = vec![0u8; 4096];

        loop {
            let mut name_len = name_buf.len() as u32;
            let mut data_len = data_buf.len() as u32;
            let mut val_type = 0u32;
            let err = unsafe {
                RegEnumValueW(
                    hkey,
                    index,
                    Some(PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    Some(&mut val_type),
                    Some(data_buf.as_mut_ptr()),
                    Some(&mut data_len),
                )
            };
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            index += 1;
            if err.is_err() || (val_type != REG_SZ.0 && val_type != REG_EXPAND_SZ.0) {
                continue;
            }

            let val_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let u16_len = (data_len as usize) / 2;
            let raw_u16 = unsafe {
                std::slice::from_raw_parts(data_buf.as_ptr() as *const u16, u16_len)
            };
            let trimmed_u16 = raw_u16
                .iter()
                .position(|&c| c == 0)
                .map(|p| &raw_u16[..p])
                .unwrap_or(raw_u16);
            let command = String::from_utf16_lossy(trimmed_u16);
            let enabled = approved.get(&val_name).copied().unwrap_or(true);
            let exe_path = extract_exe_from_command(&command);

            items.push(StartupEntry {
                id: format!("{location}:{val_name}"),
                name: val_name.clone(),
                command,
                exe_path,
                location: location.to_string(),
                enabled,
                can_toggle,
                approved_subkey: approved_key.map(str::to_string),
                value_name: val_name,
            });
        }
    }

    // Enumerate user and common Startup folders.
    let mut folders = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        folders.push((
            std::path::PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup"),
            "Carpeta de inicio (usuario)",
        ));
    }
    if let Ok(progdata) = std::env::var("PROGRAMDATA") {
        folders.push((
            std::path::PathBuf::from(progdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup"),
            "Carpeta de inicio (sistema)",
        ));
    }

    for (folder, loc) in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if file_name.eq_ignore_ascii_case("desktop.ini") || file_name.is_empty() {
                continue;
            }
            let display = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&file_name)
                .to_string();
            let path_str = path.to_string_lossy().to_string();
            items.push(StartupEntry {
                id: format!("{loc}:{file_name}"),
                name: display,
                command: path_str.clone(),
                exe_path: Some(path_str),
                location: loc.to_string(),
                enabled: true,
                can_toggle: false,
                approved_subkey: None,
                value_name: file_name,
            });
        }
    }

    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    items
}

#[cfg(windows)]
fn set_windows_startup_enabled(entry: &StartupEntry, enabled: bool) -> Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_BINARY, REG_OPTION_NON_VOLATILE,
        RegCreateKeyExW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    if !entry.can_toggle {
        anyhow::bail!(
            "Cambiar elementos globales o de carpeta del sistema requiere permisos de Administrador."
        );
    }

    let subkey = entry
        .approved_subkey
        .as_deref()
        .unwrap_or(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

    let wide_sub: Vec<u16> = OsStr::new(subkey)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let wide_name: Vec<u16> = OsStr::new(&entry.value_name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_sub.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    };
    if err.is_err() {
        anyhow::bail!(
            "No se pudo abrir la clave de inicio del usuario (código {}).",
            err.0
        );
    }
    let _guard = RegKeyGuard(hkey);

    let data: [u8; 12] = if enabled {
        [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    } else {
        [0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    };

    let set_err = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            REG_BINARY,
            Some(&data),
        )
    };
    if set_err.is_err() {
        anyhow::bail!(
            "Windows rechazó actualizar '{}' (código {}).",
            entry.name,
            set_err.0
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_startup_items_runs_without_panicking() {
        let items = list_startup_items();
        let _ = items;
    }
}

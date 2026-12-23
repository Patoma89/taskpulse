use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Category of Windows startup item so enabling/disabling targets the right OS backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StartupKind {
    #[default]
    RegistryUser,
    RegistryMachine,
    StartupFolderUser,
    StartupFolderMachine,
    ScheduledTask,
}

/// Startup program entry discovered from Windows Run registry keys, Startup folders, and Scheduled Tasks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupEntry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub exe_path: Option<String>,
    pub location: String,
    #[serde(default)]
    pub trigger: String,
    pub enabled: bool,
    pub can_toggle: bool,
    #[serde(default)]
    pub kind: StartupKind,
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
    let specs: &[(HKEY, &str, &str, StartupKind, Option<&str>)] = &[
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Registro (usuario actual)",
            StartupKind::RegistryUser,
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Registro (todos los usuarios)",
            StartupKind::RegistryMachine,
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            "Registro (todos los usuarios, 32 bits)",
            StartupKind::RegistryMachine,
            Some(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32"),
        ),
    ];

    for &(root, subkey, location, kind, approved_key) in specs {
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
                trigger: "Al iniciar sesión".to_string(),
                enabled,
                can_toggle: true,
                kind,
                approved_subkey: approved_key.map(str::to_string),
                value_name: val_name,
            });
        }
    }

    // Enumerate user and common Startup folders.
    let approved_folder_subkey =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";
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
            HKEY_CURRENT_USER,
            StartupKind::StartupFolderUser,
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
            HKEY_LOCAL_MACHINE,
            StartupKind::StartupFolderMachine,
        ));
    }

    for (folder, loc, root_key, kind) in folders {
        let approved = read_startup_approved_map(root_key, approved_folder_subkey);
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
            let enabled = approved.get(&file_name).copied().unwrap_or(true);
            items.push(StartupEntry {
                id: format!("{loc}:{file_name}"),
                name: display,
                command: path_str.clone(),
                exe_path: Some(path_str),
                location: loc.to_string(),
                trigger: "Al iniciar sesión".to_string(),
                enabled,
                can_toggle: true,
                kind,
                approved_subkey: Some(approved_folder_subkey.to_string()),
                value_name: file_name,
            });
        }
    }

    scan_scheduled_tasks(&mut items);

    items.sort_by_key(|a| a.name.to_lowercase());
    items
}

#[cfg(windows)]
fn scan_scheduled_tasks(out: &mut Vec<StartupEntry>) {
    let win_dir = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("WINDIR"))
        .unwrap_or_else(|_| r"C:\Windows".to_string());
    let tasks_root = std::path::PathBuf::from(win_dir)
        .join("System32")
        .join("Tasks");
    if !tasks_root.is_dir() {
        return;
    }

    let mut stack = vec![(tasks_root.clone(), 0usize)];
    let mut added = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        if depth > 3 || added >= 120 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if added >= 120 {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                let rel_lower = path
                    .strip_prefix(&tasks_root)
                    .map(|p| p.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                if rel_lower.starts_with(r"microsoft\windows")
                    || rel_lower.starts_with(r"microsoft\office")
                {
                    continue;
                }
                stack.push((path, depth + 1));
            } else if path.is_file() {
                let Ok(bytes) = std::fs::read(&path) else {
                    continue;
                };
                if bytes.len() > 256 * 1024 {
                    continue;
                }
                let xml = decode_task_xml(&bytes);
                let Some((trigger, command, enabled)) = parse_scheduled_task_xml(&xml) else {
                    continue;
                };
                let rel_name = path
                    .strip_prefix(&tasks_root)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| {
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    });
                let display_name = rel_name
                    .rsplit('\\')
                    .next()
                    .unwrap_or(&rel_name)
                    .to_string();
                let exe_path = extract_exe_from_command(&command);
                out.push(StartupEntry {
                    id: format!("task:{rel_name}"),
                    name: display_name,
                    command,
                    exe_path,
                    location: "Tarea programada".to_string(),
                    trigger,
                    enabled,
                    can_toggle: true,
                    kind: StartupKind::ScheduledTask,
                    approved_subkey: None,
                    value_name: rel_name,
                });
                added += 1;
            }
        }
    }
}

fn decode_task_xml(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

fn xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let val = xml[start..end].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

fn parse_scheduled_task_xml(xml: &str) -> Option<(String, String, bool)> {
    let trigger = if xml.contains("<LogonTrigger") {
        "Al iniciar sesión"
    } else if xml.contains("<BootTrigger") {
        "Al arrancar"
    } else if xml.contains("<ScheduleByDay") {
        "Diario"
    } else if xml.contains("<ScheduleByWeek") {
        "Semanal"
    } else if xml.contains("<ScheduleByMonth") {
        "Mensual"
    } else if xml.contains("<TimeTrigger") || xml.contains("<CalendarTrigger") {
        "Programado"
    } else {
        return None;
    };

    let cmd = xml_tag_text(xml, "Command")?;
    let args = xml_tag_text(xml, "Arguments");
    let full_cmd = match args {
        Some(a) => format!("{cmd} {a}"),
        None => cmd,
    };
    let enabled = xml_tag_text(xml, "Enabled")
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    Some((trigger.to_string(), full_cmd, enabled))
}

pub fn normalize_scheduled_task_name(value_name: &str) -> String {
    if value_name.starts_with('\\') {
        value_name.to_string()
    } else {
        format!("\\{value_name}")
    }
}

#[cfg(windows)]
fn set_windows_startup_enabled(entry: &StartupEntry, enabled: bool) -> Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_BINARY,
        REG_OPTION_NON_VOLATILE, RegCreateKeyExW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    if entry.kind == StartupKind::ScheduledTask {
        let tn = normalize_scheduled_task_name(&entry.value_name);
        let flag = if enabled { "/ENABLE" } else { "/DISABLE" };
        let output = std::process::Command::new("schtasks.exe")
            .args(["/Change", "/TN", &tn, flag])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| anyhow::anyhow!("No se pudo ejecutar schtasks.exe: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            let lower = detail.to_ascii_lowercase();
            if lower.contains("acceso denegado")
                || lower.contains("access is denied")
                || lower.contains("error: access")
            {
                anyhow::bail!(
                    "Permiso denegado: ejecuta TaskPulse como Administrador para cambiar la tarea '{}'.",
                    entry.name
                );
            }
            anyhow::bail!(
                "No se pudo cambiar la tarea '{}': {}",
                entry.name,
                if detail.is_empty() {
                    format!("código {}", output.status.code().unwrap_or(-1))
                } else {
                    detail
                }
            );
        }
        return Ok(());
    }

    let (root_key, is_machine) = match entry.kind {
        StartupKind::RegistryMachine | StartupKind::StartupFolderMachine => {
            (HKEY_LOCAL_MACHINE, true)
        }
        _ => (HKEY_CURRENT_USER, false),
    };

    let subkey = entry
        .approved_subkey
        .as_deref()
        .unwrap_or(match entry.kind {
            StartupKind::StartupFolderUser | StartupKind::StartupFolderMachine => {
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder"
            }
            _ => r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
        });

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
            root_key,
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
        if err == ERROR_ACCESS_DENIED && is_machine {
            anyhow::bail!(
                "Permiso denegado: ejecuta TaskPulse como Administrador para modificar elementos globales del sistema."
            );
        }
        anyhow::bail!(
            "No se pudo abrir la clave de inicio (código {}).",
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
        if set_err == ERROR_ACCESS_DENIED && is_machine {
            anyhow::bail!(
                "Permiso denegado: ejecuta TaskPulse como Administrador para modificar elementos globales del sistema."
            );
        }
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

    #[test]
    fn parse_scheduled_task_xml_extracts_trigger_and_command() {
        let xml = r#"<Task><Triggers><CalendarTrigger><ScheduleByDay /></CalendarTrigger></Triggers><Settings><Enabled>false</Enabled></Settings><Actions><Exec><Command>C:\App\sync.exe</Command><Arguments>--quiet</Arguments></Exec></Actions></Task>"#;
        let parsed = parse_scheduled_task_xml(xml).expect("should parse");
        assert_eq!(parsed.0, "Diario");
        assert_eq!(parsed.1, r"C:\App\sync.exe --quiet");
        assert!(!parsed.2);
    }

    #[test]
    fn normalize_scheduled_task_name_prefixes_backslash() {
        assert_eq!(normalize_scheduled_task_name("OneDrive"), r"\OneDrive");
        assert_eq!(normalize_scheduled_task_name(r"\Vendor\Updater"), r"\Vendor\Updater");
        assert_eq!(StartupKind::default(), StartupKind::RegistryUser);
    }
}

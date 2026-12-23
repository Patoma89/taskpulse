use serde::{Deserialize, Serialize};

use crate::ProcessEntry;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessDetails {
    pub pid: u32,
    pub file_description: Option<String>,
    pub company_name: Option<String>,
    pub parent_name: Option<String>,
    pub child_count: usize,
    pub started_at: String,
    pub username: Option<String>,
    pub integrity_level: String,
    pub architecture: String,
    pub priority_label: String,
    pub session_id: Option<u32>,
    pub thread_count: Option<u32>,
    pub handle_count: Option<u32>,
    pub kernel_time_secs: f64,
    pub user_time_secs: f64,
    pub affinity_mask: Option<usize>,
    pub system_affinity_mask: Option<usize>,
    pub loaded_modules: Vec<String>,
}

/// Inspects rich process metadata using clean-room Win32 APIs.
pub fn inspect_process_details(
    pid: u32,
    exe_path: Option<&str>,
    all_processes: &[ProcessEntry],
) -> ProcessDetails {
    let parent_pid = all_processes
        .iter()
        .find(|p| p.pid == pid)
        .and_then(|p| p.parent_pid);
    let parent_name = parent_pid
        .and_then(|ppid| all_processes.iter().find(|p| p.pid == ppid))
        .map(|p| p.name.clone());
    let child_count = all_processes
        .iter()
        .filter(|p| p.parent_pid == Some(pid))
        .count();

    let mut details = ProcessDetails {
        pid,
        parent_name,
        child_count,
        started_at: "—".to_string(),
        integrity_level: "—".to_string(),
        architecture: "—".to_string(),
        priority_label: "—".to_string(),
        ..Default::default()
    };

    #[cfg(windows)]
    {
        if let Some(path) = exe_path {
            let (desc, company) = read_version_strings(path);
            details.file_description = desc;
            details.company_name = company;
        }
        details.thread_count = count_process_threads(pid);
        details.session_id = read_session_id(pid);
        populate_process_handle_details(pid, &mut details);
        details.loaded_modules = read_loaded_modules(pid);
    }

    #[cfg(not(windows))]
    {
        let _ = exe_path;
    }

    details
}

/// Reads a friendly application display name (`FileDescription`, falling back to `ProductName`)
/// from a Windows executable's PE version resource.
pub fn read_exe_display_name(path: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let (desc, _company, product) = read_version_strings_inner(path);
        let clean = |s: Option<String>| {
            s.map(|v| v.trim().to_string()).filter(|v| {
                !v.is_empty() && !v.to_ascii_uppercase().starts_with("TODO:")
            })
        };
        clean(desc).or_else(|| clean(product))
    }

    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(windows)]
fn read_version_strings(path: &str) -> (Option<String>, Option<String>) {
    let (desc, company, _product) = read_version_strings_inner(path);
    (desc, company)
}

#[cfg(windows)]
fn read_version_strings_inner(path: &str) -> (Option<String>, Option<String>, Option<String>) {
    use std::ffi::c_void;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return (None, None, None);
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, buf.as_mut_ptr().cast()).is_err()
        {
            return (None, None, None);
        }

        let mut lang_cp: Option<(u16, u16)> = None;
        let trans_sub: Vec<u16> = "\\VarFileInfo\\Translation"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut trans_ptr: *mut c_void = std::ptr::null_mut();
        let mut trans_len: u32 = 0;
        if VerQueryValueW(
            buf.as_ptr().cast(),
            PCWSTR(trans_sub.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
            && !trans_ptr.is_null()
            && trans_len as usize >= 4
        {
            let pair = std::slice::from_raw_parts(trans_ptr.cast::<u16>(), 2);
            lang_cp = Some((pair[0], pair[1]));
        }

        let mut candidates = Vec::with_capacity(4);
        if let Some((lang, cp)) = lang_cp {
            candidates.push((lang, cp));
        }
        candidates.push((0x0409, 0x04b0));
        candidates.push((0x0409, 0x04e4));
        candidates.push((0x0c0a, 0x04b0));

        let query_field = |field: &str| -> Option<String> {
            for &(lang, cp) in &candidates {
                let sub = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\{field}");
                let sub_wide: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
                let mut val_ptr: *mut c_void = std::ptr::null_mut();
                let mut val_len: u32 = 0;
                if VerQueryValueW(
                    buf.as_ptr().cast(),
                    PCWSTR(sub_wide.as_ptr()),
                    &mut val_ptr,
                    &mut val_len,
                )
                .as_bool()
                    && !val_ptr.is_null()
                    && val_len > 0
                {
                    let slice =
                        std::slice::from_raw_parts(val_ptr.cast::<u16>(), val_len as usize);
                    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                    let text = String::from_utf16_lossy(&slice[..end]).trim().to_string();
                    if !text.is_empty() {
                        return Some(text);
                    }
                }
            }
            None
        };

        (
            query_field("FileDescription"),
            query_field("CompanyName"),
            query_field("ProductName"),
        )
    }
}

#[cfg(windows)]
fn count_process_threads(pid: u32) -> Option<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).ok()?;
        let mut te = THREADENTRY32 {
            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut count = 0u32;
        if Thread32First(snapshot, &mut te).is_ok() {
            loop {
                if te.th32OwnerProcessID == pid {
                    count = count.saturating_add(1);
                }
                te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
                if Thread32Next(snapshot, &mut te).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        Some(count)
    }
}

#[cfg(windows)]
fn read_session_id(pid: u32) -> Option<u32> {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let mut sid = 0u32;
    unsafe { ProcessIdToSessionId(pid, &mut sid).ok().map(|()| sid) }
}

#[cfg(windows)]
fn populate_process_handle_details(pid: u32, details: &mut ProcessDetails) {
    use windows::Win32::Foundation::{CloseHandle, FILETIME, SYSTEMTIME};
    use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows::Win32::System::SystemInformation::{
        IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
        IMAGE_FILE_MACHINE_I386, IMAGE_FILE_MACHINE_UNKNOWN,
    };
    use windows::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
        GetProcessHandleCount, GetProcessTimes, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
        IsWow64Process2, NORMAL_PRIORITY_CLASS, OpenProcess, OpenProcessToken,
        PROCESS_QUERY_LIMITED_INFORMATION, REALTIME_PRIORITY_CLASS,
    };
    use windows::Win32::System::Time::FileTimeToSystemTime;

    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return;
        };

        let prio_raw = GetPriorityClass(handle);
        if prio_raw != 0 {
            details.priority_label = match prio_raw {
                x if x == IDLE_PRIORITY_CLASS.0 => "Inactiva",
                x if x == BELOW_NORMAL_PRIORITY_CLASS.0 => "Inferior a la normal",
                x if x == NORMAL_PRIORITY_CLASS.0 => "Normal",
                x if x == ABOVE_NORMAL_PRIORITY_CLASS.0 => "Superior a la normal",
                x if x == HIGH_PRIORITY_CLASS.0 => "Alta",
                x if x == REALTIME_PRIORITY_CLASS.0 => "Tiempo real",
                _ => "Normal",
            }
            .to_string();
        }

        let mut handles = 0u32;
        if GetProcessHandleCount(handle, &mut handles).is_ok() {
            details.handle_count = Some(handles);
        }

        let mut proc_mask = 0usize;
        let mut sys_mask = 0usize;
        if windows::Win32::System::Threading::GetProcessAffinityMask(
            handle,
            &mut proc_mask,
            &mut sys_mask,
        )
        .is_ok()
        {
            details.affinity_mask = Some(proc_mask);
            details.system_affinity_mask = Some(sys_mask);
        }

        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() {
            let mut local_ft = FILETIME::default();
            let mut st = SYSTEMTIME::default();
            if FileTimeToLocalFileTime(&creation, &mut local_ft).is_ok()
                && FileTimeToSystemTime(&local_ft, &mut st).is_ok()
            {
                details.started_at = format!(
                    "{:02}/{:02}/{:04} {:02}:{:02}:{:02}",
                    st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute, st.wSecond
                );
            }
            details.kernel_time_secs = filetime_to_secs(kernel);
            details.user_time_secs = filetime_to_secs(user);
        }

        let mut proc_machine = IMAGE_FILE_MACHINE::default();
        let mut native_machine = IMAGE_FILE_MACHINE::default();
        if IsWow64Process2(handle, &mut proc_machine, Some(&mut native_machine)).is_ok() {
            let arch_machine = if proc_machine == IMAGE_FILE_MACHINE_UNKNOWN {
                native_machine
            } else {
                proc_machine
            };
            details.architecture = match arch_machine {
                IMAGE_FILE_MACHINE_AMD64 => "64 bits (x64)",
                IMAGE_FILE_MACHINE_I386 => "32 bits (x86)",
                IMAGE_FILE_MACHINE_ARM64 => "64 bits (ARM64)",
                _ => "—",
            }
            .to_string();
        }

        let mut token = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(handle, windows::Win32::Security::TOKEN_QUERY, &mut token).is_ok() {
            details.username = read_token_username(token);
            if let Some(level) = read_token_integrity(token) {
                details.integrity_level = level;
            }
            let _ = CloseHandle(token);
        }

        let _ = CloseHandle(handle);
    }
}

#[cfg(windows)]
fn read_loaded_modules(pid: u32) -> Vec<String> {
    use windows::Win32::Foundation::{CloseHandle, HMODULE};
    use windows::Win32::System::ProcessStatus::{
        K32EnumProcessModulesEx, K32GetModuleBaseNameW, LIST_MODULES_ALL,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid)
        else {
            return Vec::new();
        };

        let mut modules = vec![HMODULE::default(); 256];
        let mut needed = 0u32;
        let ok = K32EnumProcessModulesEx(
            handle,
            modules.as_mut_ptr(),
            (modules.len() * std::mem::size_of::<HMODULE>()) as u32,
            &mut needed,
            LIST_MODULES_ALL.0,
        );
        if !ok.as_bool() {
            let _ = CloseHandle(handle);
            return Vec::new();
        }

        let count = (needed as usize / std::mem::size_of::<HMODULE>()).min(modules.len());
        let mut names = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut buf = [0u16; 260];
        for &hmod in &modules[..count] {
            let len = K32GetModuleBaseNameW(handle, Some(hmod), &mut buf);
            if len > 0 {
                let name = String::from_utf16_lossy(&buf[..len as usize]);
                let key = name.to_ascii_lowercase();
                if seen.insert(key) {
                    names.push(name);
                }
            }
        }
        let _ = CloseHandle(handle);
        names.sort_by_key(|n| n.to_ascii_lowercase());
        names.truncate(40);
        names
    }
}

#[cfg(windows)]
fn filetime_to_secs(ft: windows::Win32::Foundation::FILETIME) -> f64 {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    ticks as f64 / 10_000_000.0
}

#[cfg(windows)]
unsafe fn read_token_username(token: windows::Win32::Foundation::HANDLE) -> Option<String> {
    use windows::Win32::Security::{
        GetTokenInformation, LookupAccountSidW, SID_NAME_USE, TOKEN_USER, TokenUser,
    };
    use windows::core::{PCWSTR, PWSTR};

    unsafe {
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .ok()?;

        let token_user = &*(buf.as_ptr().cast::<TOKEN_USER>());
        let mut name_buf = [0u16; 256];
        let mut domain_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let mut domain_len = domain_buf.len() as u32;
        let mut sid_use = SID_NAME_USE::default();

        LookupAccountSidW(
            PCWSTR::null(),
            token_user.User.Sid,
            Some(PWSTR(name_buf.as_mut_ptr())),
            &mut name_len,
            Some(PWSTR(domain_buf.as_mut_ptr())),
            &mut domain_len,
            &mut sid_use,
        )
        .ok()?;

        let user = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let domain = String::from_utf16_lossy(&domain_buf[..domain_len as usize]);
        if domain.is_empty() {
            Some(user)
        } else {
            Some(format!(r"{domain}\{user}"))
        }
    }
}

#[cfg(windows)]
unsafe fn read_token_integrity(token: windows::Win32::Foundation::HANDLE) -> Option<String> {
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TokenIntegrityLevel,
    };

    unsafe {
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed);
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .ok()?;

        let label = &*(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
        let sid = label.Label.Sid;
        let count_ptr = GetSidSubAuthorityCount(sid);
        if count_ptr.is_null() {
            return None;
        }
        let count = *count_ptr as u32;
        if count == 0 {
            return None;
        }
        let rid_ptr = GetSidSubAuthority(sid, count - 1);
        if rid_ptr.is_null() {
            return None;
        }
        let rid = *rid_ptr;
        let level = if rid >= 0x4000 {
            "Sistema"
        } else if rid >= 0x3000 {
            "Alto (elevado)"
        } else if rid >= 0x2100 {
            "Medio alto"
        } else if rid >= 0x2000 {
            "Medio"
        } else if rid >= 0x1000 {
            "Bajo"
        } else {
            "No confiable"
        };
        Some(level.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_current_process_details() {
        let pid = std::process::id();
        let exe = std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().to_string());
        let details = inspect_process_details(pid, exe.as_deref(), &[]);
        assert_eq!(details.pid, pid);
        #[cfg(windows)]
        {
            assert!(details.thread_count.unwrap_or(0) >= 1);
            assert_ne!(details.architecture, "—");
        }
    }
}

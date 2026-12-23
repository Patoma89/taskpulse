use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppWindowInfo {
    pub hwnd: usize,
    pub pid: u32,
    pub title: String,
    pub is_hung: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProcessKind {
    Application,
    #[default]
    Background,
    WindowsSystem,
}

impl ProcessKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Application => "Aplicación",
            Self::Background => "Segundo plano",
            Self::WindowsSystem => "Sistema",
        }
    }
}

/// Enumerates visible top-level taskbar windows grouped by owning PID, including hung detection.
pub fn enumerate_visible_windows() -> HashMap<u32, Vec<AppWindowInfo>> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::{HWND, LPARAM};
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextLengthW,
            GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible,
            WS_EX_TOOLWINDOW,
        };
        use windows::core::BOOL;

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }
                if let Ok(owner) = GetWindow(hwnd, GW_OWNER)
                    && !owner.0.is_null()
                {
                    return BOOL(1);
                }
                let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
                    return BOOL(1);
                }
                let mut cloaked: u32 = 0;
                if DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED,
                    (&mut cloaked as *mut u32).cast::<c_void>(),
                    std::mem::size_of::<u32>() as u32,
                )
                .is_ok()
                    && cloaked != 0
                {
                    return BOOL(1);
                }
                let len = GetWindowTextLengthW(hwnd);
                if len <= 0 {
                    return BOOL(1);
                }
                let mut buf = vec![0u16; (len as usize).saturating_add(1)];
                let read = GetWindowTextW(hwnd, &mut buf);
                if read <= 0 {
                    return BOOL(1);
                }
                let title = String::from_utf16_lossy(&buf[..read as usize])
                    .trim()
                    .to_string();
                if title.is_empty() {
                    return BOOL(1);
                }

                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == 0 {
                    return BOOL(1);
                }
                let is_hung = IsHungAppWindow(hwnd).as_bool();
                let map = &mut *(lparam.0 as *mut HashMap<u32, Vec<AppWindowInfo>>);
                map.entry(pid).or_default().push(AppWindowInfo {
                    hwnd: hwnd.0 as usize,
                    pid,
                    title,
                    is_hung,
                });
                BOOL(1)
            }
        }

        let mut map: HashMap<u32, Vec<AppWindowInfo>> = HashMap::new();
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM((&mut map as *mut HashMap<_, _>) as isize));
        }
        map
    }

    #[cfg(not(windows))]
    {
        HashMap::new()
    }
}

/// Restores (if minimized) and brings the given window handle to the foreground asynchronously.
pub fn focus_window_hwnd(hwnd_raw: usize) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
        };
        let hwnd = HWND(hwnd_raw as *mut c_void);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

/// Minimizes the given window handle asynchronously.
pub fn minimize_window_hwnd(hwnd_raw: usize) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SW_MINIMIZE, ShowWindowAsync};
        let hwnd = HWND(hwnd_raw as *mut c_void);
        unsafe {
            let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
        }
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

/// Requests closing the given window handle via `WM_CLOSE`.
pub fn close_window_hwnd(hwnd_raw: usize) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        let hwnd = HWND(hwnd_raw as *mut c_void);
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

/// Returns `true` for known core Windows kernel/OS processes.
pub fn is_windows_system_process(pid: u32, name: &str) -> bool {
    if pid <= 4 {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "system"
            | "system idle process"
            | "registry"
            | "memory compression"
            | "secure system"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "lsaiso.exe"
            | "svchost.exe"
            | "fontdrvhost.exe"
            | "winlogon.exe"
            | "dwm.exe"
            | "sihost.exe"
            | "ctfmon.exe"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerate_visible_windows_runs_cleanly() {
        let _ = enumerate_visible_windows();
        assert!(is_windows_system_process(4, "System"));
        assert!(is_windows_system_process(120, "Memory Compression"));
        assert!(!is_windows_system_process(9999, "chrome.exe"));
    }
}

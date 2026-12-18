use std::sync::mpsc;

#[derive(Debug, Clone, Copy)]
pub struct TrayWorkArea {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone)]
pub enum TrayEvent {
    LeftClick,
    RightClick {
        x: f32,
        y: f32,
        work: TrayWorkArea,
    },
    HoverEnter {
        x: f32,
        y: f32,
        work: TrayWorkArea,
    },
    HoverLeave,
}

pub use imp::{
    TrayController, hide_main_window, show_main_window, toggle_main_window,
};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
        DeleteObject, GetDC, GetDeviceCaps, GetMonitorInfoW, LOGPIXELSX, MONITOR_DEFAULTTONEAREST,
        MONITORINFO, MonitorFromPoint, ReleaseDC,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon, DispatchMessageW,
        EnumWindows, GetCursorPos, GetMessageW, GetWindowTextW, GetWindowThreadProcessId, HICON,
        ICONINFO, IsIconic, IsWindowVisible, KillTimer, MSG, PostMessageW, PostQuitMessage,
        RegisterClassW, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, SetTimer,
        ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
        WM_DESTROY, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
    };
    use windows::core::{BOOL, w};

    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_TRAY_REFRESH: u32 = WM_APP + 2;
    const TRAY_ICON_ID: u32 = 1;
    const HOVER_TIMER_ID: usize = 1;

    struct SharedMetrics {
        tip: String,
        visible: bool,
    }

    pub struct TrayController {
        hwnd_raw: usize,
        shared: Arc<Mutex<SharedMetrics>>,
        closed: Arc<AtomicBool>,
    }

    struct HostState {
        tx: mpsc::Sender<TrayEvent>,
        shared: Arc<Mutex<SharedMetrics>>,
        hicon: HICON,
        added: bool,
        hovering: bool,
        hover_emitted: bool,
    }

    impl TrayController {
        pub fn start(
            initial_visible: bool,
            suppress_native_tip: bool,
        ) -> Option<(Self, mpsc::Receiver<TrayEvent>)> {
            let (tx, rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Option<usize>>(1);
            let shared = Arc::new(Mutex::new(SharedMetrics {
                tip: if suppress_native_tip {
                    String::new()
                } else {
                    "TaskPulse".to_string()
                },
                visible: initial_visible,
            }));
            let shared_clone = Arc::clone(&shared);

            std::thread::Builder::new()
                .name("taskpulse-tray".to_string())
                .spawn(move || unsafe {
                    run_tray_thread(tx, shared_clone, ready_tx);
                })
                .ok()?;

            let hwnd_raw = ready_rx.recv().ok()??;
            Some((
                Self {
                    hwnd_raw,
                    shared,
                    closed: Arc::new(AtomicBool::new(false)),
                },
                rx,
            ))
        }

        pub fn update_metrics(
            &self,
            cpu_pct: f32,
            mem_pct: f32,
            gpu_pct: Option<f32>,
            visible: bool,
            suppress_native_tip: bool,
        ) {
            if self.closed.load(Ordering::Relaxed) {
                return;
            }
            let tip = if suppress_native_tip {
                String::new()
            } else if let Some(gpu) = gpu_pct {
                format!(
                    "TaskPulse — CPU {:.0}% · RAM {:.0}% · GPU {:.0}%",
                    cpu_pct, mem_pct, gpu
                )
            } else {
                format!("TaskPulse — CPU {:.0}% · RAM {:.0}%", cpu_pct, mem_pct)
            };
            if let Ok(mut guard) = self.shared.lock() {
                guard.tip = tip;
                guard.visible = visible;
            }
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut c_void);
                let _ = PostMessageW(Some(hwnd), WM_TRAY_REFRESH, WPARAM(0), LPARAM(0));
            }
        }

        pub fn shutdown(&self) {
            if self.closed.swap(true, Ordering::SeqCst) {
                return;
            }
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut c_void);
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }

    impl Drop for TrayController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    unsafe fn run_tray_thread(
        tx: mpsc::Sender<TrayEvent>,
        shared: Arc<Mutex<SharedMetrics>>,
        ready_tx: mpsc::SyncSender<Option<usize>>,
    ) {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("TaskPulseTrayHostClass");

            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("TaskPulseTrayHost"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();

            if hwnd.0.is_null() {
                let _ = ready_tx.send(None);
                return;
            }

            let hicon = create_taskpulse_hicon();
            let initial_visible = shared.lock().map(|g| g.visible).unwrap_or(true);
            let mut state = Box::new(HostState {
                tx,
                shared,
                hicon,
                added: false,
                hovering: false,
                hover_emitted: false,
            });

            if initial_visible {
                sync_tray_icon(hwnd, &mut state);
            }

            let ptr = Box::into_raw(state);
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                ptr as isize,
            );

            let _ = ready_tx.send(Some(hwnd.0 as usize));

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let boxed = Box::from_raw(ptr);
            if !boxed.hicon.0.is_null() {
                let _ = DestroyIcon(boxed.hicon);
            }
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            let state_ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            ) as *mut HostState;

            match msg {
                WM_TRAYICON => {
                    if !state_ptr.is_null() {
                        let st = &mut *state_ptr;
                        let event_id = (lparam.0 as u32) & 0xFFFF;
                        match event_id {
                            WM_LBUTTONUP => {
                                st.hovering = false;
                                st.hover_emitted = false;
                                let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID);
                                let _ = st.tx.send(TrayEvent::LeftClick);
                            }
                            WM_RBUTTONUP => {
                                st.hovering = false;
                                st.hover_emitted = false;
                                let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID);
                                let _ = st.tx.send(TrayEvent::HoverLeave);
                                let (x, y, work) = cursor_dip_and_work_area(hwnd);
                                let _ = st.tx.send(TrayEvent::RightClick { x, y, work });
                            }
                            WM_MOUSEMOVE if !st.hovering => {
                                st.hovering = true;
                                let _ = SetTimer(Some(hwnd), HOVER_TIMER_ID, 200, None);
                            }
                            _ => {}
                        }
                    }
                    LRESULT(0)
                }
                WM_TIMER if wparam.0 == HOVER_TIMER_ID && !state_ptr.is_null() => {
                    let st = &mut *state_ptr;
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() {
                        let id = NOTIFYICONIDENTIFIER {
                            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                            hWnd: hwnd,
                            uID: TRAY_ICON_ID,
                            ..Default::default()
                        };
                        let over = match Shell_NotifyIconGetRect(&id) {
                            Ok(r) => {
                                pt.x >= r.left - 12
                                    && pt.x <= r.right + 12
                                    && pt.y >= r.top - 12
                                    && pt.y <= r.bottom + 12
                            }
                            Err(_) => false,
                        };
                        if over {
                            if !st.hover_emitted {
                                st.hover_emitted = true;
                                let (x, y, work) = cursor_dip_and_work_area(hwnd);
                                let _ = st.tx.send(TrayEvent::HoverEnter { x, y, work });
                            }
                        } else {
                            st.hovering = false;
                            let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID);
                            if st.hover_emitted {
                                st.hover_emitted = false;
                                let _ = st.tx.send(TrayEvent::HoverLeave);
                            }
                        }
                    }
                    LRESULT(0)
                }
                WM_TRAY_REFRESH => {
                    if !state_ptr.is_null() {
                        sync_tray_icon(hwnd, &mut *state_ptr);
                    }
                    LRESULT(0)
                }
                WM_CLOSE => {
                    if !state_ptr.is_null() {
                        let st = &mut *state_ptr;
                        if st.added {
                            remove_tray_icon(hwnd);
                            st.added = false;
                        }
                    }
                    let _ = KillTimer(Some(hwnd), HOVER_TIMER_ID);
                    let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    unsafe fn sync_tray_icon(hwnd: HWND, st: &mut HostState) {
        let (tip, visible) = st
            .shared
            .lock()
            .map(|g| (g.tip.clone(), g.visible))
            .unwrap_or_else(|_| ("TaskPulse".to_string(), true));

        if !visible {
            if st.added {
                unsafe { remove_tray_icon(hwnd) };
                st.added = false;
            }
            return;
        }

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: st.hicon,
            ..Default::default()
        };
        let tip_w: Vec<u16> = tip.encode_utf16().take(127).collect();
        for (dst, src) in nid.szTip.iter_mut().zip(tip_w.iter()) {
            *dst = *src;
        }

        unsafe {
            if st.added {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            } else if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                st.added = true;
            }
        }
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    unsafe fn cursor_dip_and_work_area(hwnd: HWND) -> (f32, f32, TrayWorkArea) {
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let id = NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: hwnd,
                uID: TRAY_ICON_ID,
                ..Default::default()
            };
            let anchor_pt = match Shell_NotifyIconGetRect(&id) {
                Ok(r) => POINT {
                    x: (r.left + r.right) / 2,
                    y: (r.top + r.bottom) / 2,
                },
                Err(_) => pt,
            };

            let dc = GetDC(None);
            let dpi_x = GetDeviceCaps(Some(dc), LOGPIXELSX);
            let _ = ReleaseDC(None, dc);
            let scale = (dpi_x as f32 / 96.0).max(1.0);

            let hmon = MonitorFromPoint(anchor_pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let work = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let rc: RECT = mi.rcWork;
                TrayWorkArea {
                    left: rc.left as f32 / scale,
                    top: rc.top as f32 / scale,
                    right: rc.right as f32 / scale,
                    bottom: rc.bottom as f32 / scale,
                }
            } else {
                TrayWorkArea {
                    left: 0.0,
                    top: 0.0,
                    right: 1920.0,
                    bottom: 1040.0,
                }
            };

            (
                anchor_pt.x as f32 / scale,
                anchor_pt.y as f32 / scale,
                work,
            )
        }
    }

    unsafe fn create_taskpulse_hicon() -> HICON {
        unsafe {
            let size = 32i32;
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbm_color) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                return HICON::default();
            };
            if bits.is_null() {
                let _ = DeleteObject(hbm_color.into());
                return HICON::default();
            }

            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size * size) as usize);
            for y in 0..size {
                for x in 0..size {
                    let rx = (x as f32 + 0.5) / size as f32;
                    let ry = (y as f32 + 0.5) / size as f32;
                    let dx = (rx - 0.5).abs();
                    let dy = (ry - 0.5).abs();
                    let in_box = dx <= 0.44 && dy <= 0.44 && (dx - 0.28).max(0.0).hypot((dy - 0.28).max(0.0)) <= 0.16;
                    let mut pixel: u32 = 0;
                    if in_box {
                        // Deep slate background + bright cyan pulse line
                        let on_pulse = (y - 16).abs() <= 1 && (4..8).contains(&x)
                            || (y - 16).abs() <= 1 && (24..28).contains(&x)
                            || ((8..12).contains(&x) && (y - (16 - (x - 8) * 2)).abs() <= 1)
                            || ((12..18).contains(&x) && (y - (8 + (x - 12) * 3)).abs() <= 2)
                            || ((18..24).contains(&x) && (y - (24 - (x - 18) * 2)).abs() <= 1);
                        pixel = if on_pulse || dx > 0.39 || dy > 0.39 {
                            0xFF_38_BD_F8
                        } else {
                            0xFF_18_1E_29
                        };
                    }
                    pixels[(y * size + x) as usize] = pixel;
                }
            }

            let mask_bytes = vec![0u8; ((size * size) / 8) as usize];
            let hbm_mask = CreateBitmap(size, size, 1, 1, Some(mask_bytes.as_ptr().cast()));
            let info = ICONINFO {
                fIcon: BOOL(1),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: hbm_color,
            };
            let hicon = CreateIconIndirect(&info).unwrap_or_default();
            let _ = DeleteObject(hbm_color.into());
            let _ = DeleteObject(hbm_mask.into());
            hicon
        }
    }

    fn find_main_taskpulse_hwnd() -> Option<HWND> {
        struct Search {
            pid: u32,
            found: Option<HWND>,
        }
        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let search = &mut *(lparam.0 as *mut Search);
                let mut win_pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
                if win_pid == search.pid {
                    let mut buf = [0u16; 64];
                    let len = GetWindowTextW(hwnd, &mut buf);
                    if len > 0 {
                        let title = String::from_utf16_lossy(&buf[..len as usize]);
                        if title == "TaskPulse" {
                            search.found = Some(hwnd);
                            return BOOL(0);
                        }
                    }
                }
                BOOL(1)
            }
        }

        let mut search = Search {
            pid: unsafe { GetCurrentProcessId() },
            found: None,
        };
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM((&mut search as *mut Search) as isize));
        }
        search.found
    }

    pub fn show_main_window() {
        if let Some(hwnd) = find_main_taskpulse_hwnd() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn hide_main_window() {
        if let Some(hwnd) = find_main_taskpulse_hwnd() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub fn toggle_main_window(hide_to_tray: bool) {
        if let Some(hwnd) = find_main_taskpulse_hwnd() {
            unsafe {
                let visible = IsWindowVisible(hwnd).as_bool();
                let minimized = IsIconic(hwnd).as_bool();
                if !visible || minimized {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                } else if hide_to_tray {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    let _ = ShowWindow(hwnd, SW_MINIMIZE);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub struct TrayController;

    impl TrayController {
        pub fn start(
            _initial_visible: bool,
            _suppress_native_tip: bool,
        ) -> Option<(Self, mpsc::Receiver<TrayEvent>)> {
            None
        }

        pub fn update_metrics(
            &self,
            _cpu_pct: f32,
            _mem_pct: f32,
            _gpu_pct: Option<f32>,
            _visible: bool,
            _suppress_native_tip: bool,
        ) {
        }

        pub fn shutdown(&self) {}
    }

    pub fn show_main_window() {}
    pub fn hide_main_window() {}
    pub fn toggle_main_window(_hide_to_tray: bool) {}
}

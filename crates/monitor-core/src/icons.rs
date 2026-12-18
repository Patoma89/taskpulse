/// Raw 32-bit BGRA bitmap data extracted from a native executable icon.
#[derive(Debug, Clone)]
pub struct RawIconBgra {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Extracts the native shell icon for an executable path as a top-down 32-bit BGRA buffer.
pub fn extract_exe_icon_bgra(exe_path: &str) -> Option<RawIconBgra> {
    if exe_path.trim().is_empty() {
        return None;
    }

    #[cfg(windows)]
    {
        extract_windows_icon(exe_path)
    }

    #[cfg(not(windows))]
    {
        let _ = exe_path;
        None
    }
}

#[cfg(windows)]
fn extract_windows_icon(exe_path: &str) -> Option<RawIconBgra> {
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    use windows::core::PCWSTR;

    struct IconGuard(windows::Win32::UI::WindowsAndMessaging::HICON);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                unsafe {
                    let _ = DestroyIcon(self.0);
                }
            }
        }
    }

    struct BitmapGuard(windows::Win32::Graphics::Gdi::HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                unsafe {
                    let _ = DeleteObject(self.0.into());
                }
            }
        }
    }

    struct DcGuard(windows::Win32::Graphics::Gdi::HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                unsafe {
                    let _ = ReleaseDC(None, self.0);
                }
            }
        }
    }

    let wide: Vec<u16> = OsStr::new(exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut sfi = SHFILEINFOW::default();
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut sfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || sfi.hIcon.0.is_null() {
        return None;
    }
    let _icon_guard = IconGuard(sfi.hIcon);

    let mut icon_info = ICONINFO::default();
    unsafe {
        if GetIconInfo(sfi.hIcon, &mut icon_info).is_err() {
            return None;
        }
    }
    let _color_guard = BitmapGuard(icon_info.hbmColor);
    let _mask_guard = BitmapGuard(icon_info.hbmMask);

    if icon_info.hbmColor.0.is_null() {
        return None;
    }

    let mut bmp = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            icon_info.hbmColor.into(),
            size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut _),
        )
    };
    if got == 0 {
        return None;
    }

    let width = bmp.bmWidth;
    let height = bmp.bmHeight.abs();
    if width <= 0 || height <= 0 || width > 128 || height > 128 {
        return None;
    }

    let hdc = unsafe { GetDC(None) };
    if hdc.0.is_null() {
        return None;
    }
    let _dc_guard = DcGuard(hdc);

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // Top-down BGRA
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let pixel_count = (width as usize) * (height as usize);
    let mut buf = vec![0u8; pixel_count * 4];
    let lines = unsafe {
        GetDIBits(
            hdc,
            icon_info.hbmColor,
            0,
            height as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return None;
    }

    // Legacy icons without an embedded alpha channel leave every alpha byte as 0.
    // Reconstruct alpha from hbmMask when needed.
    let has_alpha = buf.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha && !icon_info.hbmMask.0.is_null() {
        let mut mask_buf = vec![0u8; pixel_count * 4];
        let mask_lines = unsafe {
            GetDIBits(
                hdc,
                icon_info.hbmMask,
                0,
                height as u32,
                Some(mask_buf.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        if mask_lines > 0 {
            for (px, mask_px) in buf
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(mask_buf.as_chunks::<4>().0.iter())
            {
                px[3] = if mask_px[0] == 0 { 255 } else { 0 };
            }
        } else {
            for px in buf.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
    }

    Some(RawIconBgra {
        width: width as u32,
        height: height as u32,
        bgra: buf,
    })
}

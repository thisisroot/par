use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
pub struct WindowIconHandles {
    pub big: isize,
    pub small: isize,
}

#[cfg(not(target_os = "windows"))]
pub struct WindowIconHandles;

impl Default for WindowIconHandles {
    fn default() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self { big: 0, small: 0 }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for WindowIconHandles {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
        unsafe {
            if self.big != 0 {
                let _ = DestroyIcon(HICON(self.big as *mut std::ffi::c_void));
            }
            if self.small != 0 {
                let _ = DestroyIcon(HICON(self.small as *mut std::ffi::c_void));
            }
        }
    }
}

pub fn saved_icon_path(data_dir: &Path) -> PathBuf {
    data_dir.join("current-icon.ico")
}

pub fn saved_icon_rgba_path(data_dir: &Path) -> PathBuf {
    data_dir.join("current-icon.rgba")
}

pub fn save_icon_rgba(
    data_dir: &Path,
    big_rgba: &[u8],
    big_size: u32,
    small_rgba: &[u8],
    small_size: u32,
) -> Result<(), String> {
    let big_expected = (big_size as usize)
        .checked_mul(big_size as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Icon dimensions overflow".to_string())?;
    let small_expected = (small_size as usize)
        .checked_mul(small_size as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Icon dimensions overflow".to_string())?;
    if big_rgba.len() != big_expected || small_rgba.len() != small_expected {
        return Err("Invalid RGBA icon buffer sizes".into());
    }
    let _ = std::fs::create_dir_all(data_dir);
    let mut buf = Vec::with_capacity(8 + big_rgba.len() + small_rgba.len());
    buf.extend_from_slice(&big_size.to_le_bytes());
    buf.extend_from_slice(&small_size.to_le_bytes());
    buf.extend_from_slice(big_rgba);
    buf.extend_from_slice(small_rgba);
    let path = saved_icon_rgba_path(data_dir);
    let tmp = path.with_extension("rgba.tmp");
    std::fs::write(&tmp, &buf).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).or_else(|_| {
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&tmp, &path)
    }).map_err(|e| e.to_string())
}

#[cfg(target_os = "windows")]
pub fn create_hicon_from_rgba(rgba: &[u8], width: u32, height: u32) -> Result<isize, String> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPV5HEADER, BI_BITFIELDS, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Icon dimensions overflow".to_string())?;
    if rgba.len() != expected || width == 0 || height == 0 {
        return Err("Invalid RGBA icon buffer".into());
    }

    unsafe {
        let mut hdr = BITMAPV5HEADER::default();
        hdr.bV5Size = size_of::<BITMAPV5HEADER>() as u32;
        hdr.bV5Width = width as i32;
        hdr.bV5Height = -(height as i32); // top-down DIB
        hdr.bV5Planes = 1;
        hdr.bV5BitCount = 32;
        hdr.bV5Compression = BI_BITFIELDS;
        hdr.bV5RedMask = 0x00FF_0000;
        hdr.bV5GreenMask = 0x0000_FF00;
        hdr.bV5BlueMask = 0x0000_00FF;
        hdr.bV5AlphaMask = 0xFF00_0000;

        let mut bits: *mut c_void = std::ptr::null_mut();
        let color_bmp = CreateDIBSection(
            None,
            &hdr as *const BITMAPV5HEADER as *const _,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
        .map_err(|e| format!("CreateDIBSection failed: {e}"))?;

        if color_bmp.is_invalid() || bits.is_null() {
            return Err("CreateDIBSection returned null".into());
        }

        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, expected);
        for i in (0..expected).step_by(4) {
            // RGBA -> BGRA
            dst[i] = rgba[i + 2];
            dst[i + 1] = rgba[i + 1];
            dst[i + 2] = rgba[i];
            dst[i + 3] = rgba[i + 3];
        }

        let stride = (((width as usize) + 15) / 16) * 2;
        let mask_bytes = vec![0u8; stride * (height as usize)];
        let mask_bmp = CreateBitmap(
            width as i32,
            height as i32,
            1,
            1,
            Some(mask_bytes.as_ptr() as *const c_void),
        );
        if mask_bmp.is_invalid() {
            let _ = DeleteObject(color_bmp.into());
            return Err("CreateBitmap failed".into());
        }

        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };

        let hicon_res = CreateIconIndirect(&info);
        let _ = DeleteObject(color_bmp.into());
        let _ = DeleteObject(mask_bmp.into());

        let hicon = hicon_res.map_err(|e| format!("CreateIconIndirect failed: {e}"))?;
        if hicon.is_invalid() {
            return Err("CreateIconIndirect returned invalid handle".into());
        }
        Ok(hicon.0 as isize)
    }
}

#[cfg(target_os = "windows")]
pub fn destroy_hicon(handle: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
    if handle != 0 {
        unsafe {
            let _ = DestroyIcon(HICON(handle as *mut std::ffi::c_void));
        }
    }
}

#[cfg(target_os = "windows")]
pub fn apply_window_hicons(
    hwnd_raw: *mut std::ffi::c_void,
    handles: &mut WindowIconHandles,
    big_rgba: &[u8],
    big_size: u32,
    small_rgba: &[u8],
    small_size: u32,
) -> Result<(), String> {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, SetClassLongPtrW, GCLP_HICON, GCLP_HICONSM, ICON_BIG, ICON_SMALL, WM_SETICON,
    };

    let new_big = create_hicon_from_rgba(big_rgba, big_size, big_size)?;
    let new_small = match create_hicon_from_rgba(small_rgba, small_size, small_size) {
        Ok(h) => h,
        Err(e) => {
            destroy_hicon(new_big);
            return Err(e);
        }
    };

    let hwnd = HWND(hwnd_raw);
    unsafe {
        SetClassLongPtrW(hwnd, GCLP_HICON, new_big);
        SetClassLongPtrW(hwnd, GCLP_HICONSM, new_small);
        SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(new_big)));
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(new_small)),
        );
    }

    let old_big = handles.big;
    let old_small = handles.small;
    handles.big = new_big;
    handles.small = new_small;
    destroy_hicon(old_big);
    destroy_hicon(old_small);
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn apply_saved_ico_on_startup(
    hwnd_raw: *mut std::ffi::c_void,
    handles: &mut WindowIconHandles,
    data_dir: &Path,
) {
    let rgba_path = saved_icon_rgba_path(data_dir);
    let Ok(buf) = std::fs::read(&rgba_path) else {
        return;
    };
    if buf.len() < 8 {
        return;
    }
    let big_size = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let small_size = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    if big_size == 0 || small_size == 0 || big_size > 512 || small_size > 512 {
        return;
    }
    let Some(big_len) = (big_size as usize)
        .checked_mul(big_size as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    let Some(small_len) = (small_size as usize)
        .checked_mul(small_size as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if buf.len() != 8 + big_len + small_len {
        return;
    }
    let big_rgba = &buf[8..8 + big_len];
    let small_rgba = &buf[8 + big_len..8 + big_len + small_len];
    let _ = apply_window_hicons(hwnd_raw, handles, big_rgba, big_size, small_rgba, small_size);
}

#[cfg(target_os = "windows")]
pub fn get_system_icon_sizes() -> (u32, u32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXICON, SM_CXSMICON};
    unsafe {
        let big = (GetSystemMetrics(SM_CXICON) as u32).clamp(24, 128);
        let small = (GetSystemMetrics(SM_CXSMICON) as u32).clamp(16, 64);
        (big, small)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_system_icon_sizes() -> (u32, u32) {
    (32, 16)
}

pub fn save_ico_bytes(data_dir: &Path, ico_bytes: &[u8]) -> Result<(), String> {
    if ico_bytes.len() < 22 || ico_bytes.len() > 2_000_000 {
        return Err("Invalid ICO payload size".into());
    }
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let target = saved_icon_path(data_dir);
    let tmp = data_dir.join("current-icon.ico.tmp");
    std::fs::write(&tmp, ico_bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS,
    };

    #[test]
    fn replacing_icon_200_times_does_not_leak_gdi_or_user_handles() {
        let rgba = vec![180u8; 32 * 32 * 4];
        let small = vec![180u8; 16 * 16 * 4];
        let mut handles = WindowIconHandles::default();

        // Warm up once
        let h1 = create_hicon_from_rgba(&rgba, 32, 32).expect("warm big");
        let h2 = create_hicon_from_rgba(&small, 16, 16).expect("warm small");
        handles.big = h1;
        handles.small = h2;

        let gdi_before = unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        let user_before = unsafe { GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS) };

        for _ in 0..200 {
            let nb = create_hicon_from_rgba(&rgba, 32, 32).expect("big");
            let ns = create_hicon_from_rgba(&small, 16, 16).expect("small");
            let ob = handles.big;
            let os = handles.small;
            handles.big = nb;
            handles.small = ns;
            destroy_hicon(ob);
            destroy_hicon(os);
        }

        let gdi_after = unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        let user_after = unsafe { GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS) };

        assert!(
            gdi_after <= gdi_before + 2,
            "GDI handles grew from {gdi_before} to {gdi_after}"
        );
        assert!(
            user_after <= user_before + 2,
            "USER handles grew from {user_before} to {user_after}"
        );
    }
}

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// Transparent margin around the visible popover menu for soft drop shadows.
pub const GLASS_MARGIN: f64 = 20.0;

/// In-memory backdrop snapshot of the main window area, never persisted to disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlassBackdrop {
    pub src: String,
    pub w: f64,
    pub h: f64,
}

/// Computes downscaled capture dimensions so large displays stay fast while preserving
/// smooth blur detail.
pub fn compute_capture_size(w: i32, h: i32) -> (i32, i32) {
    let div = if w > 1600 || h > 1000 { 6 } else { 4 };
    ((w / div).max(1), (h / div).max(1))
}

/// Detects a blank all-zero pixel buffer (e.g. occluded or failed GDI screen copy).
pub fn is_blank_capture(px: &[u8]) -> bool {
    px.is_empty() || px.iter().all(|&b| b == 0)
}

/// Encodes 24-bit BGR bottom-up pixels into a `data:image/bmp;base64,...` URL.
pub fn encode_bmp_data_url(dw: i32, dh: i32, px: &[u8]) -> String {
    let total_len = 54 + px.len();
    let mut bmp = Vec::with_capacity(total_len);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(total_len as u32).to_le_bytes());
    bmp.extend_from_slice(&[0u8; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&dw.to_le_bytes());
    bmp.extend_from_slice(&dh.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 24]);
    bmp.extend_from_slice(px);

    let mut out = String::with_capacity(22 + (bmp.len() * 4) / 3 + 4);
    out.push_str("data:image/bmp;base64,");
    BASE64.encode_string(&bmp, &mut out);
    out
}

/// Returns true when Windows transparency effects are disabled or High Contrast mode is active.
#[cfg(target_os = "windows")]
pub fn system_prefers_solid() -> bool {
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    use windows_core::w;

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        lpsz_default_scheme: *mut u16,
    }
    const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;

    unsafe {
        let mut hc = HighContrastW {
            cb_size: std::mem::size_of::<HighContrastW>() as u32,
            dw_flags: 0,
            lpsz_default_scheme: std::ptr::null_mut(),
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cb_size,
            Some(&mut hc as *mut _ as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && (hc.dw_flags & HCF_HIGHCONTRASTON) != 0
        {
            return true;
        }

        let mut val: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut std::ffi::c_void),
            Some(&mut size),
        );
        if status.is_ok() && val == 0 {
            return true;
        }
    }
    false
}

#[cfg(not(target_os = "windows"))]
pub fn system_prefers_solid() -> bool {
    false
}

/// Captures the screen region covered by the main window client area at downscaled
/// resolution and returns an in-memory BMP data URL. Intended to run off the UI thread.
#[cfg(target_os = "windows")]
pub fn capture_window_backdrop(
    hwnd_raw: isize,
    w: i32,
    h: i32,
    scale_factor: f64,
) -> Option<GlassBackdrop> {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::*;

    if hwnd_raw == 0 || w <= 0 || h <= 0 || scale_factor <= 0.0 {
        return None;
    }

    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    let (dw, dh) = compute_capture_size(w, h);
    let stride = ((dw * 3 + 3) / 4) * 4;
    let mut px = vec![0u8; (stride * dh) as usize];

    unsafe {
        let mut origin = POINT::default();
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return None;
        }
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.is_invalid() {
            ReleaseDC(None, screen);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen, dw, dh);
        if bmp.is_invalid() {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return None;
        }
        let old = SelectObject(mem, bmp.into());
        let _ = SetStretchBltMode(mem, HALFTONE);
        let ok = StretchBlt(mem, 0, 0, dw, dh, Some(screen), origin.x, origin.y, w, h, SRCCOPY)
            .as_bool();
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: dw,
            biHeight: dh,
            biPlanes: 1,
            biBitCount: 24,
            ..Default::default()
        };
        SelectObject(mem, old);
        let got = if ok {
            GetDIBits(
                mem,
                bmp,
                0,
                dh as u32,
                Some(px.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !ok || got == 0 {
            return None;
        }
    }

    if is_blank_capture(&px) {
        return None;
    }

    let src = encode_bmp_data_url(dw, dh, &px);
    Some(GlassBackdrop {
        src,
        w: w as f64 / scale_factor,
        h: h as f64 / scale_factor,
    })
}

#[cfg(not(target_os = "windows"))]
pub fn capture_window_backdrop(
    _hwnd_raw: isize,
    _w: i32,
    _h: i32,
    _scale_factor: f64,
) -> Option<GlassBackdrop> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_capture_size_scales_down_large_resolutions() {
        assert_eq!(compute_capture_size(1320, 860), (330, 215));
        assert_eq!(compute_capture_size(2560, 1440), (426, 240));
        assert_eq!(compute_capture_size(2, 2), (1, 1));
    }

    #[test]
    fn blank_capture_is_rejected_and_non_empty_bmp_encodes() {
        assert!(is_blank_capture(&[]));
        assert!(is_blank_capture(&vec![0u8; 64]));
        assert!(!is_blank_capture(&[0, 0, 12, 0]));

        let px = [20u8, 40, 80, 0];
        let url = encode_bmp_data_url(1, 1, &px);
        assert!(url.starts_with("data:image/bmp;base64,Qk0"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn desktop_backdrop_capture_runs_within_budget() {
        use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
        let hwnd = unsafe { GetDesktopWindow() }.0 as isize;
        for (w, h) in [(1320, 860), (2560, 1440)] {
            let t0 = std::time::Instant::now();
            let cap = capture_window_backdrop(hwnd, w, h, 1.0);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!("glass_capture {w}x{h}: {ms:.2}ms bytes={}", cap.as_ref().map(|c| c.src.len()).unwrap_or(0));
            assert!(ms < 250.0, "capture took too long: {ms:.2}ms");
        }
    }
}

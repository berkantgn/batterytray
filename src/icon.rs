//! Draws the tray icon: the lowest battery percentage as a coloured number.

use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Colour for a level (RGB).
pub fn level_color(level: Option<u8>, low: u8) -> (u8, u8, u8) {
    match level {
        None => (150, 150, 150),
        Some(l) if l <= low => (235, 64, 52),
        Some(l) if l <= 50 => (255, 170, 0),
        Some(_) => (40, 200, 90),
    }
}

/// Renders `text` centred on a transparent square icon. Caller owns the HICON.
pub fn render(text: &str, rgb: (u8, u8, u8)) -> HICON {
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16) * 2; // draw at 2x, Windows scales down smoothly
        let dc = CreateCompatibleDC(std::ptr::null_mut());

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size;
        bmi.bmiHeader.biHeight = -size; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let old_bmp = SelectObject(dc, color as HGDIOBJ);

        // White text on black; the brightness becomes the alpha channel.
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        pixels.fill(0);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);

        let face = wide("Segoe UI");
        let text_w = wide(text);
        let n = (text_w.len() - 1) as i32;

        // Largest font that fits the width.
        let mut height = size + size / 4;
        let mut font: HFONT;
        loop {
            font = CreateFontW(
                -height,
                0,
                0,
                0,
                FW_BOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                (DEFAULT_PITCH as u32) | ((FF_SWISS as u32) << 4),
                face.as_ptr(),
            );
            let old = SelectObject(dc, font as HGDIOBJ);
            let mut ext = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, text_w.as_ptr(), n, &mut ext);
            SelectObject(dc, old);
            if ext.cx <= size + size / 16 || height <= 8 {
                break;
            }
            DeleteObject(font as HGDIOBJ);
            height -= 1;
        }

        let old_font = SelectObject(dc, font as HGDIOBJ);
        let mut rect = RECT {
            left: -size / 8,
            top: 0,
            right: size + size / 8,
            bottom: size,
        };
        DrawTextW(
            dc,
            text_w.as_ptr(),
            n,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        GdiFlush();
        SelectObject(dc, old_font);
        DeleteObject(font as HGDIOBJ);

        let (r, g, b) = rgb;
        for p in pixels.iter_mut() {
            let v = *p;
            let a = ((v >> 16) & 0xFF).max((v >> 8) & 0xFF).max(v & 0xFF);
            *p = (a << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }

        SelectObject(dc, old_bmp);
        let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask as HGDIOBJ);
        DeleteObject(color as HGDIOBJ);
        DeleteDC(dc);
        icon
    }
}

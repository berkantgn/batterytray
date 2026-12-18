//! A tiny modal text-input window (Win32 has no built-in InputBox).

use std::cell::RefCell;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETSEL;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID_EDIT: i32 = 100;

thread_local! {
    static RESULT: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    static EDIT: RefCell<HWND> = const { RefCell::new(std::ptr::null_mut()) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xFFFF) as i32;
            if id == IDOK {
                let edit = EDIT.with(|e| *e.borrow());
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
                let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                RESULT.with(|r| *r.borrow_mut() = Some(Some(text)));
                DestroyWindow(hwnd);
                return 0;
            }
            if id == IDCANCEL {
                RESULT.with(|r| *r.borrow_mut() = Some(None));
                DestroyWindow(hwnd);
                return 0;
            }
        }
        WM_CLOSE => {
            RESULT.with(|r| *r.borrow_mut() = Some(None));
            DestroyWindow(hwnd);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Shows the dialog and returns the entered text, or None if cancelled.
pub fn ask(title: &str, prompt: &str, initial: &str, ok: &str, cancel: &str) -> Option<String> {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("BatteryTrayInput");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.hbrBackground = (COLOR_BTNFACE + 1) as usize as HBRUSH;
        RegisterClassW(&wc); // fails harmlessly if already registered

        let (w, h) = (470, 160);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
        let title_w = wide(title);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            title_w.as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }

        let face = wide("Segoe UI");
        let font = CreateFontW(
            -15,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        );

        let make = |class: &str,
                    text: &str,
                    style: u32,
                    ex: u32,
                    x: i32,
                    y: i32,
                    w: i32,
                    h: i32,
                    id: i32| {
            let c = wide(class);
            let t = wide(text);
            let ctl = CreateWindowExW(
                ex,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                w,
                h,
                hwnd,
                id as isize as HMENU,
                hinst,
                std::ptr::null(),
            );
            SendMessageW(ctl, WM_SETFONT, font as WPARAM, 1);
            ctl
        };

        make("STATIC", prompt, 0, 0, 14, 12, 430, 20, -1);
        let edit = make(
            "EDIT",
            initial,
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            WS_EX_CLIENTEDGE,
            14,
            36,
            430,
            26,
            ID_EDIT,
        );
        make(
            "BUTTON",
            ok,
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            0,
            262,
            76,
            88,
            28,
            IDOK,
        );
        make("BUTTON", cancel, WS_TABSTOP, 0, 356, 76, 88, 28, IDCANCEL);
        EDIT.with(|e| *e.borrow_mut() = edit);
        RESULT.with(|r| *r.borrow_mut() = None);

        SetForegroundWindow(hwnd);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, -1);

        let mut msg: MSG = std::mem::zeroed();
        while RESULT.with(|r| r.borrow().is_none())
            && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0
        {
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(font as HGDIOBJ);
        RESULT.with(|r| r.borrow_mut().take()).flatten()
    }
}

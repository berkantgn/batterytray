//! BatteryTray: battery levels of wireless devices in the Windows system tray.
#![windows_subsystem = "windows"]

mod config;
mod devices;
mod i18n;
mod icon;
mod input;

use config::Config;
use devices::{Battery, ProviderStatus, ReadResult};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const WM_RESULTS: u32 = WM_APP + 2;
const TIMER_ID: usize = 1;

const CMD_REFRESH: usize = 10;
const CMD_AUTOSTART: usize = 11;
const CMD_BT_SETTINGS: usize = 12;
const CMD_OPEN_FOLDER: usize = 13;
const CMD_ABOUT: usize = 14;
const CMD_EXIT: usize = 15;
const CMD_RENAME_BASE: usize = 1000;
const CMD_RESET_BASE: usize = 2000;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APP_NAME: &str = "BatteryTray";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

struct Entry {
    battery: Battery,
    seen: Instant,
    stale: bool,
}

struct App {
    hwnd: HWND,
    cfg: Config,
    entries: HashMap<String, Entry>,
    statuses: Vec<ProviderStatus>,
    warned: std::collections::HashSet<String>,
    icon: HICON,
    worker: Sender<()>,
    busy: bool,
    /// Device ids in menu order, so menu command ids map back to devices.
    menu_ids: Vec<String>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
static RESULTS: Mutex<Option<ReadResult>> = Mutex::new(None);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

impl App {
    fn display_name(&self, b: &Battery) -> String {
        self.cfg
            .names
            .get(&b.id)
            .cloned()
            .unwrap_or_else(|| b.name.clone())
    }

    /// Sorted by level, lowest first.
    fn sorted(&self) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self.entries.values().collect();
        v.sort_by(|a, b| {
            a.battery
                .level
                .cmp(&b.battery.level)
                .then(a.battery.id.cmp(&b.battery.id))
        });
        v
    }

    fn notify_data(&self) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid
    }

    fn update_tray(&mut self, add: bool) {
        let s = i18n::get();
        let list = self.sorted();
        let (text, level) = match list.first() {
            Some(e) => (e.battery.level.to_string(), Some(e.battery.level)),
            None if self.busy && add => ("…".to_string(), None),
            None => ("–".to_string(), None),
        };
        let tip = if list.is_empty() {
            if self.busy {
                format!("BatteryTray: {}", s.reading)
            } else {
                format!("BatteryTray: {}", s.no_devices)
            }
        } else {
            list.iter()
                .map(|e| {
                    format!(
                        "{}: {}",
                        self.display_name(&e.battery),
                        s.pct(e.battery.level)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };

        let new_icon = icon::render(&text, icon::level_color(level, self.cfg.low_threshold));
        let mut nid = self.notify_data();
        nid.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = new_icon;
        copy_wide(&mut nid.szTip, &tip);
        unsafe {
            Shell_NotifyIconW(if add { NIM_ADD } else { NIM_MODIFY }, &nid);
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
            }
        }
        self.icon = new_icon;
    }

    fn balloon(&self, title: &str, text: &str) {
        let mut nid = self.notify_data();
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_WARNING;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, text);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    fn start_read(&mut self) {
        if !self.busy {
            self.busy = true;
            let _ = self.worker.send(());
        }
    }

    fn apply_results(&mut self, r: ReadResult) {
        self.busy = false;
        let now = Instant::now();
        for e in self.entries.values_mut() {
            e.stale = true;
        }
        for b in r.batteries {
            self.entries.insert(
                b.id.clone(),
                Entry {
                    battery: b,
                    seen: now,
                    stale: false,
                },
            );
        }
        let keep = Duration::from_secs(self.cfg.keep_hours as u64 * 3600);
        self.entries
            .retain(|_, e| now.duration_since(e.seen) <= keep);
        self.statuses = r.statuses;

        // Low battery warnings: once per device, reset after it charges.
        let s = i18n::get();
        let low = self.cfg.low_threshold;
        let mut warn = Vec::new();
        for e in self.entries.values().filter(|e| !e.stale) {
            let b = &e.battery;
            if b.level <= low && !b.charging && !self.warned.contains(&b.id) {
                warn.push((
                    b.id.clone(),
                    format!("{}: {}", self.display_name(b), s.pct(b.level)),
                ));
            } else if b.level > low.saturating_add(5) {
                self.warned.remove(&b.id);
            }
        }
        for (id, text) in warn {
            self.balloon(s.low_battery, &text);
            self.warned.insert(id);
        }
        self.update_tray(false);
    }

    fn status_line(&self, st: &ProviderStatus) -> Option<String> {
        let s = i18n::get();
        if st.source == "Bluetooth" {
            return None;
        }
        // Only mention vendors whose hardware is plugged in.
        if !st.found_hardware {
            return None;
        }
        let tpl = if st.count > 0 {
            s.status_ok
        } else {
            s.status_none
        };
        Some(
            tpl.replace("{source}", st.source)
                .replace("{n}", &st.count.to_string()),
        )
    }

    /// Builds the popup menu. Shown by `show_menu` after the App borrow is released.
    fn build_menu(&mut self) -> HMENU {
        let s = i18n::get();
        unsafe {
            let menu = CreatePopupMenu();
            self.menu_ids.clear();

            let list: Vec<(String, String, bool)> = self
                .sorted()
                .iter()
                .map(|e| {
                    let b = &e.battery;
                    let mut line = format!("{}  —  {}", self.display_name(b), s.pct(b.level));
                    if b.approx {
                        line += &format!(" ({})", s.approx);
                    }
                    if b.charging {
                        line += &format!("  ⚡ {}", s.charging);
                    }
                    if e.stale {
                        let mins = e.seen.elapsed().as_secs() / 60;
                        line += &format!("  ({} {} {})", s.last_seen, mins, s.minutes);
                    }
                    (b.id.clone(), line, self.cfg.names.contains_key(&b.id))
                })
                .collect();

            if list.is_empty() {
                let t = wide(if self.busy { s.reading } else { s.no_devices });
                AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, t.as_ptr());
            }
            for (i, (id, line, renamed)) in list.iter().enumerate() {
                let sub = CreatePopupMenu();
                let t = wide(s.rename);
                AppendMenuW(sub, MF_STRING, CMD_RENAME_BASE + i, t.as_ptr());
                if *renamed {
                    let t = wide(s.reset_name);
                    AppendMenuW(sub, MF_STRING, CMD_RESET_BASE + i, t.as_ptr());
                }
                let t = wide(line);
                AppendMenuW(menu, MF_POPUP, sub as usize, t.as_ptr());
                self.menu_ids.push(id.clone());
            }

            let lines: Vec<String> = self
                .statuses
                .iter()
                .filter_map(|st| self.status_line(st))
                .collect();
            if !lines.is_empty() {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                for l in lines {
                    let t = wide(&l);
                    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, t.as_ptr());
                }
            }

            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let add = |id: usize, text: &str, flags: u32| {
                let t = wide(text);
                AppendMenuW(menu, MF_STRING | flags, id, t.as_ptr());
            };
            add(
                CMD_REFRESH,
                s.refresh,
                if self.busy { MF_GRAYED } else { 0 },
            );
            add(
                CMD_AUTOSTART,
                s.start_with_windows,
                if autostart_enabled() { MF_CHECKED } else { 0 },
            );
            add(CMD_BT_SETTINGS, s.bluetooth_settings, 0);
            add(CMD_OPEN_FOLDER, s.open_settings_folder, 0);
            add(CMD_ABOUT, s.about, 0);
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            add(CMD_EXIT, s.exit, 0);

            menu
        }
    }
}

/// The menu runs a modal loop that keeps dispatching timer and result
/// messages, so it must not be shown while App is borrowed.
fn show_menu(hwnd: HWND) {
    let Some(menu) = with_app(|a| a.build_menu()) else {
        return;
    };
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if cmd > 0 {
            handle_command(hwnd, cmd as usize);
        }
    }
}

fn exe_path() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) };
    String::from_utf16_lossy(&buf[..n as usize])
}

fn autostart_enabled() -> bool {
    unsafe {
        let key = wide(RUN_KEY);
        let name = wide(APP_NAME);
        let mut size = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) == 0
    }
}

fn set_autostart(on: bool) {
    unsafe {
        let key = wide(RUN_KEY);
        let name = wide(APP_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) != 0 {
            return;
        }
        if on {
            let value = wide(&format!("\"{}\"", exe_path()));
            RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * 2) as u32,
            );
        } else {
            RegDeleteValueW(hkey, name.as_ptr());
        }
        RegCloseKey(hkey);
    }
}

fn shell_open(target: &str) {
    let verb = wide("open");
    let t = wide(target);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            t.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

fn handle_command(hwnd: HWND, cmd: usize) {
    let s = i18n::get();
    match cmd {
        CMD_REFRESH => {
            with_app(|a| a.start_read());
        }
        CMD_AUTOSTART => set_autostart(!autostart_enabled()),
        CMD_BT_SETTINGS => shell_open("ms-settings:bluetooth"),
        CMD_OPEN_FOLDER => {
            let _ = std::fs::create_dir_all(config::dir());
            shell_open(&config::dir().to_string_lossy());
        }
        CMD_ABOUT => {
            let text = wide(&s.about_text.replace("{version}", env!("CARGO_PKG_VERSION")));
            let title = wide(APP_NAME);
            unsafe {
                MessageBoxW(
                    hwnd,
                    text.as_ptr(),
                    title.as_ptr(),
                    MB_OK | MB_ICONINFORMATION,
                )
            };
        }
        CMD_EXIT => unsafe {
            DestroyWindow(hwnd);
        },
        c if (CMD_RENAME_BASE..CMD_RESET_BASE).contains(&c) => {
            // Gather what the dialog needs, then release the App borrow before
            // opening it (the dialog runs its own message loop).
            let info = with_app(|a| {
                let id = a.menu_ids.get(c - CMD_RENAME_BASE)?.clone();
                let e = a.entries.get(&id)?;
                Some((
                    id,
                    a.display_name(&e.battery),
                    e.battery.name.clone(),
                    e.battery.source,
                ))
            })
            .flatten();
            if let Some((id, current, original, source)) = info {
                let prompt = format!("{}   ({}: {})", s.rename_prompt, source, original);
                if let Some(new) = input::ask(s.rename_title, &prompt, &current, s.ok, s.cancel) {
                    let new = new.trim().to_string();
                    with_app(|a| {
                        if new.is_empty() || new == original {
                            a.cfg.names.remove(&id);
                        } else {
                            a.cfg.names.insert(id, new);
                        }
                        a.cfg.save();
                        a.update_tray(false);
                    });
                }
            }
        }
        c if c >= CMD_RESET_BASE => {
            with_app(|a| {
                if let Some(id) = a.menu_ids.get(c - CMD_RESET_BASE).cloned() {
                    a.cfg.names.remove(&id);
                    a.cfg.save();
                    a.update_tray(false);
                }
            });
        }
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match lp as u32 {
                WM_RBUTTONUP | WM_LBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            handle_command(hwnd, wp & 0xFFFF);
            0
        }
        WM_TIMER => {
            with_app(|a| a.start_read());
            0
        }
        WM_RESULTS => {
            if let Some(r) = RESULTS.lock().ok().and_then(|mut g| g.take()) {
                with_app(|a| a.apply_results(r));
            }
            0
        }
        WM_DESTROY => {
            with_app(|a| {
                let nid = a.notify_data();
                Shell_NotifyIconW(NIM_DELETE, &nid);
                if !a.icon.is_null() {
                    DestroyIcon(a.icon);
                }
            });
            PostQuitMessage(0);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            // Explorer restarted: put the icon back.
            with_app(|a| a.update_tray(true));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    unsafe {
        // One instance only.
        let mutex_name = wide("Local\\BatteryTray.SingleInstance");
        CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("BatteryTrayWindow");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);

        let tb = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tb.as_ptr()), Ordering::Relaxed);

        let title = wide(APP_NAME);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );

        // Worker thread: does all device I/O so the tray never freezes.
        let (tx, rx) = channel::<()>();
        let hwnd_val = hwnd as isize;
        std::thread::spawn(move || {
            let mut api = None;
            while rx.recv().is_ok() {
                let r = devices::read_all(&mut api);
                if let Ok(mut g) = RESULTS.lock() {
                    *g = Some(r);
                }
                PostMessageW(hwnd_val as HWND, WM_RESULTS, 0, 0);
            }
        });

        let cfg = Config::load();
        let refresh_ms = cfg.refresh_seconds.max(10) * 1000;
        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                hwnd,
                cfg,
                entries: HashMap::new(),
                statuses: Vec::new(),
                warned: Default::default(),
                icon: std::ptr::null_mut(),
                worker: tx,
                busy: false,
                menu_ids: Vec::new(),
            })
        });

        with_app(|a| {
            a.busy = true;
            a.update_tray(true);
            a.busy = false;
            a.start_read();
        });
        SetTimer(hwnd, TIMER_ID, refresh_ms, None);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

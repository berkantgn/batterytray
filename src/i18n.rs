//! UI strings. Turkish when Windows' display language is Turkish, otherwise English.
//! To add a language, add a `Strings` constant and a match arm in `get()`.

use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

pub struct Strings {
    pub no_devices: &'static str,
    pub reading: &'static str,
    pub approx: &'static str,
    pub charging: &'static str,
    pub last_seen: &'static str,
    pub minutes: &'static str,
    pub percent_first: bool,
    pub rename: &'static str,
    pub reset_name: &'static str,
    pub rename_title: &'static str,
    pub rename_prompt: &'static str,
    pub ok: &'static str,
    pub cancel: &'static str,
    pub refresh: &'static str,
    pub start_with_windows: &'static str,
    pub bluetooth_settings: &'static str,
    pub open_settings_folder: &'static str,
    pub about: &'static str,
    pub exit: &'static str,
    pub low_battery: &'static str,
    pub status_ok: &'static str,   // "{source}: {n} device(s)"
    pub status_none: &'static str, // "{source}: receiver found, no reply"
    pub about_text: &'static str,
}

pub const EN: Strings = Strings {
    no_devices: "No devices with battery info",
    reading: "Reading...",
    approx: "approx.",
    charging: "charging",
    last_seen: "last seen",
    minutes: "min ago",
    percent_first: false,
    rename: "Rename...",
    reset_name: "Use device name",
    rename_title: "Rename device",
    rename_prompt: "New name for this device:",
    ok: "OK",
    cancel: "Cancel",
    refresh: "Refresh",
    start_with_windows: "Start with Windows",
    bluetooth_settings: "Bluetooth settings",
    open_settings_folder: "Open settings folder",
    about: "About BatteryTray",
    exit: "Exit",
    low_battery: "Low battery",
    status_ok: "{source}: {n} device(s)",
    status_none: "{source}: found, no battery reply",
    about_text: "BatteryTray {version}\n\nShows the battery level of wireless mice, keyboards and headsets in the system tray.\nNo vendor software needed.\n\nSupported: Bluetooth, Logitech, Corsair, Razer, HyperX, SteelSeries\n\nFree software (GPL-3.0). Protocol knowledge thanks to ckb-next, OpenRazer, HeadsetControl and Solaar.",
};

pub const TR: Strings = Strings {
    no_devices: "Pil bilgisi veren cihaz yok",
    reading: "Okunuyor...",
    approx: "yaklaşık",
    charging: "şarjda",
    last_seen: "son görülme",
    minutes: "dk önce",
    percent_first: true,
    rename: "Yeniden adlandır...",
    reset_name: "Cihazın kendi adına dön",
    rename_title: "Yeniden adlandır",
    rename_prompt: "Bu cihaz için yeni isim:",
    ok: "Tamam",
    cancel: "İptal",
    refresh: "Yenile",
    start_with_windows: "Windows ile başlat",
    bluetooth_settings: "Bluetooth ayarları",
    open_settings_folder: "Ayarlar klasörünü aç",
    about: "BatteryTray hakkında",
    exit: "Çıkış",
    low_battery: "Pil azaldı",
    status_ok: "{source}: {n} cihaz",
    status_none: "{source}: bulundu, pil cevabı yok",
    about_text: "BatteryTray {version}\n\nKablosuz mouse, klavye ve kulaklıkların pil seviyesini sistem tepsisinde gösterir.\nÜretici yazılımı gerekmez.\n\nDesteklenenler: Bluetooth, Logitech, Corsair, Razer, HyperX, SteelSeries\n\nÖzgür yazılım (GPL-3.0). Protokol bilgisi için ckb-next, OpenRazer, HeadsetControl ve Solaar projelerine teşekkürler.",
};

impl Strings {
    /// "%85" in Turkish, "85%" in English.
    pub fn pct(&self, level: u8) -> String {
        if self.percent_first {
            format!("%{level}")
        } else {
            format!("{level}%")
        }
    }
}

pub fn get() -> &'static Strings {
    let lang = unsafe { GetUserDefaultUILanguage() } & 0x3FF; // primary language id
    match lang {
        0x1F => &TR,
        _ => &EN,
    }
}

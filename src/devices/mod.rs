//! Device providers. Each vendor lives in its own module and returns a list of
//! [`Battery`] readings. To add a vendor, create a module with a
//! `pub fn read(api: &HidApi) -> Vec<Battery>` function and register it in
//! [`read_all`].

pub mod bluetooth;
pub mod corsair;
pub mod hid;
pub mod hyperx;
pub mod logitech;
pub mod razer;
pub mod steelseries;

use hidapi::HidApi;

/// One battery reading.
#[derive(Clone, Debug)]
pub struct Battery {
    /// Stable identifier used for custom names and caching (e.g. "corsair:1b1c:2b11").
    pub id: String,
    /// Name reported by the device (or a best-effort fallback).
    pub name: String,
    /// 0-100.
    pub level: u8,
    pub charging: bool,
    /// True when the device only reports coarse steps or a voltage, so the
    /// percentage is an estimate.
    pub approx: bool,
    /// Vendor/source label, e.g. "Logitech".
    pub source: &'static str,
}

/// Status line per provider, shown at the bottom of the tray menu.
#[derive(Clone, Debug)]
pub struct ProviderStatus {
    pub source: &'static str,
    pub found_hardware: bool,
    pub count: usize,
}

pub struct ReadResult {
    pub batteries: Vec<Battery>,
    pub statuses: Vec<ProviderStatus>,
}

/// Reads all providers. Runs on the worker thread; may take a few seconds.
pub fn read_all(api: &mut Option<HidApi>) -> ReadResult {
    let mut batteries = Vec::new();
    let mut statuses = Vec::new();

    // Bluetooth (via Windows' own battery property)
    let bt = bluetooth::read();
    statuses.push(ProviderStatus {
        source: "Bluetooth",
        found_hardware: true,
        count: bt.len(),
    });
    batteries.extend(bt);

    // HID-based vendors
    if api.is_none() {
        *api = HidApi::new().ok();
    } else if let Some(a) = api.as_mut() {
        let _ = a.refresh_devices();
    }

    if let Some(api) = api.as_ref() {
        type Reader = fn(&HidApi) -> (Vec<Battery>, ProviderStatus);
        let readers: [Reader; 5] = [
            logitech::read,
            corsair::read,
            razer::read,
            hyperx::read,
            steelseries::read,
        ];
        for reader in readers {
            let (list, status) = reader(api);
            batteries.extend(list);
            statuses.push(status);
        }
    }

    // Same device seen through two interfaces: keep the first.
    let mut seen = std::collections::HashSet::new();
    batteries.retain(|b| seen.insert(b.id.clone()));

    ReadResult {
        batteries,
        statuses,
    }
}

/// Linear map like Arduino's map(), clamped to 0..=100.
pub fn map_percent(value: i32, in_min: i32, in_max: i32) -> u8 {
    if in_max == in_min {
        return 0;
    }
    let v = (value - in_min) * 100 / (in_max - in_min);
    v.clamp(0, 100) as u8
}

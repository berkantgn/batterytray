//! Device providers. Each vendor lives in its own module and returns a list of
//! [`Battery`] readings. To add a vendor, create a module with a
//! `pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus)` function and register it in
//! [`read_all`].

pub mod apple;
pub mod bluetooth;
pub mod corsair;
pub mod glorious;
pub mod hid;
pub mod hid_battery;
pub mod hyperx;
pub mod logitech;
pub mod playstation;
pub mod razer;
pub mod steelseries;
pub mod xbox;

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

    // AirPods / Beats (Bluetooth LE advertisements), only when paired
    let apple = apple::read(&bluetooth::paired_names());
    if !apple.is_empty() {
        statuses.push(ProviderStatus {
            source: "Apple",
            found_hardware: true,
            count: apple.len(),
        });
    }
    batteries.extend(apple);

    // Xbox controllers (XInput)
    let (list, status) = xbox::read();
    batteries.extend(list);
    statuses.push(status);

    // HID-based vendors
    if api.is_none() {
        *api = HidApi::new().ok();
    } else if let Some(a) = api.as_mut() {
        let _ = a.refresh_devices();
    }

    if let Some(api) = api.as_ref() {
        type Reader = fn(&HidApi) -> (Vec<Battery>, ProviderStatus);
        let readers: [Reader; 7] = [
            logitech::read,
            corsair::read,
            razer::read,
            hyperx::read,
            steelseries::read,
            playstation::read,
            glorious::read,
        ];
        for reader in readers {
            let (list, status) = reader(api);
            batteries.extend(list);
            statuses.push(status);
        }

        // Standard HID battery, for everything the modules above do not know.
        let skip: Vec<(u16, u16)> = glorious::DEVICES.iter().map(|d| (d.0, d.1)).collect();
        let (list, status) = hid_battery::read(api, &skip);
        batteries.extend(list);
        statuses.push(status);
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

#[cfg(test)]
mod tests {
    /// Reads every provider on this machine and prints the result.
    /// Run with: cargo test dump_devices -- --ignored --nocapture
    #[test]
    #[ignore]
    fn dump_devices() {
        let mut api = None;
        for round in 1..=2 {
            let t = std::time::Instant::now();
            let r = super::read_all(&mut api);
            println!("round {round}: {:?}", t.elapsed());
            for b in &r.batteries {
                println!("  {b:?}");
            }
            for s in &r.statuses {
                println!("  {s:?}");
            }
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
    }
}

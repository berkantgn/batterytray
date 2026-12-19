//! Sony DualShock 4 and DualSense controllers, over USB or Bluetooth.
//! Report layout from the Linux kernel's hid-playstation driver documentation
//! (drivers/hid/hid-playstation.c), used as reference only:
//!  - DualShock 4: full input report 0x01 (USB, 64 bytes) or 0x11 (Bluetooth,
//!    78 bytes). Status byte at offset 30 (USB) / 32 (Bluetooth), counting the
//!    report id as byte 0: bits 0-3 = level 0..10 (11 = full), bit 4 = cable.
//!    The next byte, bit 2 set = the wireless adapter has no controller.
//!  - DualSense: full input report 0x01 (USB) or 0x31 (Bluetooth). Status byte
//!    at offset 53 (USB) / 54 (Bluetooth): bits 0-3 = level 0..10, bits 4-7 =
//!    state (0 discharging, 1 charging, 2 full, others = error).
//!
//! Over Bluetooth a controller sends a short report without battery data until
//! some program (Steam, a game) switches it to full reports. Switching it here
//! would break input for programs that expect the short report, so this module
//! only listens and never writes to the controller.

use super::{Battery, ProviderStatus};
use hidapi::{BusType, HidApi};
use std::time::{Duration, Instant};

const VID: u16 = 0x054C;
const DS4: &[u16] = &[0x05C4, 0x09CC];
const DS4_ADAPTER: u16 = 0x0BA0;
const DUALSENSE: u16 = 0x0CE6;
const DUALSENSE_EDGE: u16 = 0x0DF2;

fn is_ds4(pid: u16) -> bool {
    DS4.contains(&pid) || pid == DS4_ADAPTER
}

fn is_dualsense(pid: u16) -> bool {
    pid == DUALSENSE || pid == DUALSENSE_EDGE
}

fn name(pid: u16) -> &'static str {
    match pid {
        DUALSENSE => "DualSense",
        DUALSENSE_EDGE => "DualSense Edge",
        _ => "DualShock 4",
    }
}

/// Decodes the battery from one input report (report id at byte 0).
/// Returns None for reports without battery data or with an error state.
pub fn parse(pid: u16, bluetooth: bool, r: &[u8]) -> Option<(u8, bool)> {
    let id = *r.first()?;
    if is_ds4(pid) {
        let at = match (id, bluetooth) {
            (0x01, false) => 30,
            (0x11, true) => 32,
            _ => return None,
        };
        let status = *r.get(at)?;
        if pid == DS4_ADAPTER && r.get(at + 1).is_some_and(|s1| s1 & 0x04 != 0) {
            return None; // adapter without a controller
        }
        let level = status & 0x0F;
        let cable = status & 0x10 != 0;
        if cable {
            match level {
                0..=9 => Some((level * 10 + 5, true)),
                10 => Some((100, true)),
                11 => Some((100, false)),
                _ => None,
            }
        } else {
            Some(((level.min(10) * 10 + 5).min(100), false))
        }
    } else if is_dualsense(pid) {
        let at = match (id, bluetooth) {
            (0x01, false) => 53,
            (0x31, true) => 54,
            _ => return None,
        };
        let status = *r.get(at)?;
        let level = (status & 0x0F).min(10);
        match status >> 4 {
            0x0 => Some(((level * 10 + 5).min(100), false)),
            0x1 => Some(((level * 10 + 5).min(100), true)),
            0x2 => Some((100, false)),
            _ => None,
        }
    } else {
        None
    }
}

fn hash(s: &[u8]) -> u32 {
    s.iter()
        .fold(2166136261u32, |h, &b| (h ^ b as u32).wrapping_mul(16777619))
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out: Vec<Battery> = Vec::new();
    let pads: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == VID)
        .filter(|d| is_ds4(d.product_id()) || is_dualsense(d.product_id()))
        .filter(|d| d.usage_page() == 0x01 && d.usage() == 0x05) // gamepad collection
        .collect();

    for info in &pads {
        let Ok(dev) = api.open_path(info.path()) else {
            continue;
        };
        let pid = info.product_id();
        let bluetooth = matches!(info.bus_type(), BusType::Bluetooth);
        let mut buf = [0u8; 128];
        let end = Instant::now() + Duration::from_millis(500);
        let mut found = None;
        while found.is_none() && Instant::now() < end {
            match dev.read_timeout(&mut buf, 100) {
                Ok(n) if n > 0 => found = parse(pid, bluetooth, &buf[..n]),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let Some((level, charging)) = found else {
            continue;
        };
        let key = match info.serial_number() {
            Some(s) if !s.is_empty() => hash(s.as_bytes()),
            _ => hash(info.path().to_bytes()),
        };
        let id = format!("playstation:{VID:04x}:{pid:04x}:{key:08x}");
        if out.iter().any(|b| b.id == id) {
            continue;
        }
        out.push(Battery {
            id,
            name: name(pid).to_string(),
            level,
            charging,
            approx: true, // reported in 10% steps
            source: "PlayStation",
        });
    }

    let status = ProviderStatus {
        source: "PlayStation",
        found_hardware: !pads.is_empty(),
        count: out.len(),
    };
    (out, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: u8, len: usize, at: usize, status: u8) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[0] = id;
        r[at] = status;
        r
    }

    #[test]
    fn ds4_usb_on_cable_charging() {
        assert_eq!(parse(0x09CC, false, &report(0x01, 64, 30, 0x16)), Some((65, true)));
        assert_eq!(parse(0x09CC, false, &report(0x01, 64, 30, 0x1B)), Some((100, false)));
    }

    #[test]
    fn ds4_bluetooth_full_report() {
        assert_eq!(parse(0x05C4, true, &report(0x11, 78, 32, 0x04)), Some((45, false)));
        // short Bluetooth report carries no battery
        assert_eq!(parse(0x05C4, true, &report(0x01, 10, 5, 0x04)), None);
    }

    #[test]
    fn ds4_adapter_without_controller() {
        let mut r = report(0x01, 64, 30, 0x05);
        r[31] = 0x04;
        assert_eq!(parse(DS4_ADAPTER, false, &r), None);
    }

    #[test]
    fn dualsense_states() {
        assert_eq!(parse(DUALSENSE, false, &report(0x01, 64, 53, 0x07)), Some((75, false)));
        assert_eq!(parse(DUALSENSE, true, &report(0x31, 78, 54, 0x13)), Some((35, true)));
        assert_eq!(parse(DUALSENSE_EDGE, false, &report(0x01, 64, 53, 0x2A)), Some((100, false)));
        assert_eq!(parse(DUALSENSE, false, &report(0x01, 64, 53, 0xF0)), None);
        assert_eq!(parse(DUALSENSE, false, &report(0x01, 64, 53, 0x0A)), Some((100, false)));
    }
}

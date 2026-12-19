//! Any USB HID device that reports its battery the standard way, as defined in
//! the USB-IF "HID Usage Tables": Generic Device Controls page (0x06) usage
//! Battery Strength (0x20), or Battery System page (0x85) usage Absolute State
//! Of Charge (0x65). Windows' own HID parser (HidP_*) finds the value in the
//! device's report descriptor, so no per-device table is needed.
//!
//! Skipped: vendors with their own module here (they answer better there),
//! Bluetooth devices (Windows already reads those, see bluetooth.rs) and UPS
//! units (top-level Power Device collection, page 0x84).

use super::{Battery, ProviderStatus};
use hidapi::{BusType, DeviceInfo, HidApi};
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;

const PAGE_GENERIC_DEVICE: u16 = 0x06;
const USAGE_BATTERY_STRENGTH: u16 = 0x20;
const PAGE_BATTERY_SYSTEM: u16 = 0x85;
const USAGE_ABSOLUTE_STATE_OF_CHARGE: u16 = 0x65;
const PAGE_POWER_DEVICE: u16 = 0x84;

/// Vendors read by their own module: Logitech, Corsair, Razer, HyperX (Kingston
/// and HP), SteelSeries, Sony.
const OWN_MODULE_VIDS: &[u16] = &[0x046D, 0x1B1C, 0x1532, 0x0951, 0x03F0, 0x1038, 0x054C];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Scales a raw value from the descriptor's logical range to 0..=100.
pub fn scale(value: u32, min: i32, max: i32) -> Option<u8> {
    let v = value as i64;
    let (min, max) = (min as i64, max as i64);
    if max <= min || v < min || v > max {
        return None;
    }
    if min == 0 && max == 100 {
        return Some(v as u8);
    }
    Some(((v - min) * 100 / (max - min)) as u8)
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn open(path: &str) -> Option<Handle> {
    let p = wide(path);
    for access in [GENERIC_READ | GENERIC_WRITE, 0] {
        let h = unsafe {
            CreateFileW(
                p.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if h != INVALID_HANDLE_VALUE {
            return Some(Handle(h));
        }
    }
    None
}

fn battery_usage(page: u16, usage: u16) -> bool {
    (page == PAGE_GENERIC_DEVICE && usage == USAGE_BATTERY_STRENGTH)
        || (page == PAGE_BATTERY_SYSTEM && usage == USAGE_ABSOLUTE_STATE_OF_CHARGE)
}

/// Reads the battery level of one HID collection, if it has one.
fn read_level(path: &str) -> Option<u8> {
    let h = open(path)?;
    unsafe {
        let mut pp: PHIDP_PREPARSED_DATA = std::mem::zeroed();
        if HidD_GetPreparsedData(h.0, &mut pp) == 0 {
            return None;
        }
        let result = (|| {
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            if HidP_GetCaps(pp, &mut caps) != HIDP_STATUS_SUCCESS {
                return None;
            }
            for (kind, count, len) in [
                (HidP_Input, caps.NumberInputValueCaps, caps.InputReportByteLength),
                (HidP_Feature, caps.NumberFeatureValueCaps, caps.FeatureReportByteLength),
            ] {
                if count == 0 || len == 0 {
                    continue;
                }
                let mut n = count;
                let mut vcaps: Vec<HIDP_VALUE_CAPS> = vec![std::mem::zeroed(); n as usize];
                if HidP_GetValueCaps(kind, vcaps.as_mut_ptr(), &mut n, pp) != HIDP_STATUS_SUCCESS {
                    continue;
                }
                for vc in &vcaps[..n as usize] {
                    let usage = if vc.IsRange != 0 {
                        let r = vc.Anonymous.Range;
                        if !(r.UsageMin..=r.UsageMax).any(|u| battery_usage(vc.UsagePage, u)) {
                            continue;
                        }
                        (r.UsageMin..=r.UsageMax)
                            .find(|&u| battery_usage(vc.UsagePage, u))
                            .unwrap()
                    } else {
                        vc.Anonymous.NotRange.Usage
                    };
                    if !battery_usage(vc.UsagePage, usage) {
                        continue;
                    }
                    let mut buf = vec![0u8; len as usize];
                    buf[0] = vc.ReportID;
                    let got = if kind == HidP_Input {
                        HidD_GetInputReport(h.0, buf.as_mut_ptr() as _, len as u32)
                    } else {
                        HidD_GetFeature(h.0, buf.as_mut_ptr() as _, len as u32)
                    };
                    if got == 0 {
                        continue;
                    }
                    let mut value = 0u32;
                    if HidP_GetUsageValue(
                        kind,
                        vc.UsagePage,
                        vc.LinkCollection,
                        usage,
                        &mut value,
                        pp,
                        buf.as_ptr() as _,
                        len as u32,
                    ) != HIDP_STATUS_SUCCESS
                    {
                        continue;
                    }
                    if let Some(level) = scale(value, vc.LogicalMin, vc.LogicalMax) {
                        return Some(level);
                    }
                }
            }
            None
        })();
        HidD_FreePreparsedData(pp);
        result
    }
}

fn candidate(d: &DeviceInfo, skip: &[(u16, u16)]) -> bool {
    !OWN_MODULE_VIDS.contains(&d.vendor_id())
        && !skip.contains(&(d.vendor_id(), d.product_id()))
        && !matches!(d.bus_type(), BusType::Bluetooth)
        && d.usage_page() != PAGE_POWER_DEVICE
}

/// `skip`: (vendor id, product id) pairs another module already reads.
pub fn read(api: &HidApi, skip: &[(u16, u16)]) -> (Vec<Battery>, ProviderStatus) {
    let mut out: Vec<Battery> = Vec::new();
    for d in api.device_list().filter(|d| candidate(d, skip)) {
        let id = format!("hid:{:04x}:{:04x}", d.vendor_id(), d.product_id());
        if out.iter().any(|b| b.id == id) {
            continue;
        }
        let Ok(path) = d.path().to_str() else {
            continue;
        };
        let Some(level) = read_level(path) else {
            continue;
        };
        let name = d
            .product_string()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("HID {:04X}:{:04X}", d.vendor_id(), d.product_id()));
        out.push(Battery {
            id,
            name,
            level,
            charging: false,
            approx: false,
            source: "HID",
        });
    }
    let status = ProviderStatus {
        source: "HID",
        found_hardware: !out.is_empty(),
        count: out.len(),
    };
    (out, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_logical_range() {
        assert_eq!(scale(57, 0, 100), Some(57));
        assert_eq!(scale(128, 0, 255), Some(50));
        assert_eq!(scale(255, 0, 255), Some(100));
        assert_eq!(scale(3, 1, 5), Some(50));
        assert_eq!(scale(300, 0, 255), None);
        assert_eq!(scale(1, 0, 0), None);
    }

    #[test]
    fn matches_battery_usages() {
        assert!(battery_usage(0x06, 0x20));
        assert!(battery_usage(0x85, 0x65));
        assert!(!battery_usage(0x06, 0x21));
        assert!(!battery_usage(0x01, 0x20));
    }
}

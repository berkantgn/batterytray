//! Glorious wireless mice. Protocol facts from the glorious-ctl
//! (https://github.com/louis4craft/glorious-ctl) and glorious-indicator
//! (https://github.com/ikajdan/glorious-indicator) projects:
//!  - Request: 65-byte feature report id 0, byte 3 = 0x02, byte 4 = 0x02,
//!    byte 6 = 0x83, the rest zero. Wait ~50 ms, then get feature report id 0.
//!  - Reply: byte 6 must echo 0x83, byte 1 = status (0xA1 awake, 0xA4 asleep,
//!    0xA0 waking up, others unknown), byte 8 = battery percent.
//!
//! Offsets count the report id as byte 0, as hidapi's feature calls do.

use super::{Battery, ProviderStatus};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::thread::sleep;
use std::time::Duration;

const REPORT_LEN: usize = 65;
const STATUS_AWAKE: u8 = 0xA1;

/// (vendor id, product id, name) from glorious-ctl's device list.
pub const DEVICES: &[(u16, u16, &str)] = &[
    (0x258A, 0x2011, "Glorious Model D Wireless"),
    (0x258A, 0x2023, "Glorious Model D Wireless"),
    (0x258A, 0x2022, "Glorious Model O Wireless"),
    (0x258A, 0x2025, "Glorious Model D- Wireless"),
    (0x258A, 0x2033, "Glorious Model O 2 Wireless"),
    (0x258A, 0x2034, "Glorious Model D 2 PRO"),
    (0x258A, 0x2036, "Glorious Model D 2 PRO 4K/8K"),
    (0x258A, 0x201A, "Glorious Model D 2 PRO"),
    (0x22D4, 0x1503, "Glorious Model I"),
    (0x093A, 0x821A, "Glorious Model I 2 Wireless"),
    (0x093A, 0x821D, "Glorious Model I 2 Wireless"),
    (0x3794, 0xA300, "Glorious Model O3 Wireless"),
    (0x3794, 0xA312, "Glorious Model O3 Wireless"),
];

pub fn request() -> [u8; REPORT_LEN] {
    let mut w = [0u8; REPORT_LEN];
    w[3] = 0x02;
    w[4] = 0x02;
    w[6] = 0x83;
    w
}

/// Battery percent from a reply, or None when the mouse is asleep, unreachable
/// or the reply is not an answer to the battery request.
pub fn parse(r: &[u8]) -> Option<u8> {
    if r.len() < 9 || r[6] != 0x83 || r[1] != STATUS_AWAKE {
        return None;
    }
    Some(r[8].min(100))
}

fn ask(dev: &HidDevice) -> Option<u8> {
    dev.send_feature_report(&request()).ok()?;
    sleep(Duration::from_millis(50));
    let mut buf = [0u8; REPORT_LEN];
    let n = dev.get_feature_report(&mut buf).ok()?;
    parse(&buf[..n])
}

/// Vendor-defined collections first, like glorious-ctl: 0xFF01, then 0xFF00,
/// then any other vendor page, then the rest.
fn rank(d: &DeviceInfo) -> u8 {
    match d.usage_page() {
        0xFF01 => 0,
        0xFF00 => 1,
        p if p >= 0xFF00 => 2,
        _ => 3,
    }
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out: Vec<Battery> = Vec::new();
    let mut found = false;
    for &(vid, pid, name) in DEVICES {
        let mut list: Vec<&DeviceInfo> = api
            .device_list()
            .filter(|d| d.vendor_id() == vid && d.product_id() == pid)
            .collect();
        if list.is_empty() {
            continue;
        }
        found = true;
        list.sort_by_key(|d| (rank(d), -d.interface_number()));
        let id = format!("glorious:{vid:04x}:{pid:04x}");
        for info in list {
            let Ok(dev) = api.open_path(info.path()) else {
                continue;
            };
            if let Some(level) = ask(&dev) {
                out.push(Battery {
                    id: id.clone(),
                    name: name.to_string(),
                    level,
                    charging: false,
                    approx: false,
                    source: "Glorious",
                });
                break;
            }
        }
    }
    let status = ProviderStatus {
        source: "Glorious",
        found_hardware: found,
        count: out.len(),
    };
    (out, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_layout() {
        let r = request();
        assert_eq!((r[0], r[3], r[4], r[6]), (0, 0x02, 0x02, 0x83));
        assert_eq!(r.iter().filter(|&&b| b != 0).count(), 3);
    }

    #[test]
    fn parses_reply() {
        let mut r = [0u8; REPORT_LEN];
        r[1] = 0xA1;
        r[6] = 0x83;
        r[8] = 76;
        assert_eq!(parse(&r), Some(76));
        r[1] = 0xA4; // asleep
        assert_eq!(parse(&r), None);
        r[1] = 0xA1;
        r[6] = 0x00; // not our reply
        assert_eq!(parse(&r), None);
    }
}

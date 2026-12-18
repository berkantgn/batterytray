//! HyperX wireless headsets.
//! Protocol facts from HeadsetControl (https://github.com/Sapd/HeadsetControl).
//! Offsets follow hidapi conventions (report-id byte stripped when it is 0).

use super::{hid, Battery, ProviderStatus};
use hidapi::{HidApi, HidDevice};
use std::thread::sleep;
use std::time::Duration;

const VID_HP: u16 = 0x03F0;
const VID_KINGSTON: u16 = 0x0951;

struct Model {
    vid: u16,
    pids: &'static [u16],
    name: &'static str,
    usage_page: u16,
    usage: u16,
    interface: i32,
    read: fn(&HidDevice) -> Option<(u8, bool, bool)>, // (level, charging, approx)
}

const MODELS: &[Model] = &[
    Model {
        vid: VID_HP,
        pids: &[0x0696, 0x018B],
        name: "HyperX Cloud II Wireless",
        usage_page: 0xFF90,
        usage: 0x0303,
        interface: 0,
        read: cloud2_wireless,
    },
    Model {
        vid: VID_KINGSTON,
        pids: &[0x1718],
        name: "HyperX Cloud II Wireless",
        usage_page: 0,
        usage: 0,
        interface: 0,
        read: cloud2_kingston,
    },
    Model {
        vid: VID_HP,
        pids: &[0x02CC],
        name: "HyperX Cloud III S Wireless",
        usage_page: 0x01C0,
        usage: 0x0001,
        interface: 3,
        read: cloud3s_wireless,
    },
    Model {
        vid: VID_HP,
        pids: &[0x08BE],
        name: "HyperX Cloud Alpha 2 Wireless",
        usage_page: 0xFF13,
        usage: 0xFF00,
        interface: 2,
        read: alpha2_wireless,
    },
    Model {
        vid: VID_HP,
        pids: &[0x098D],
        name: "HyperX Cloud Alpha Wireless",
        usage_page: 0,
        usage: 0,
        interface: 0,
        read: alpha_wireless,
    },
    Model {
        vid: VID_KINGSTON,
        pids: &[0x16C4, 0x1723],
        name: "HyperX Cloud Flight Wireless",
        usage_page: 0,
        usage: 0,
        interface: 0,
        read: cloud_flight,
    },
];

/// Cloud II Wireless (HP dongle): 0x06 0xFF 0xBB <cmd>, level at [7], charging at [4].
fn cloud2_wireless(dev: &HidDevice) -> Option<(u8, bool, bool)> {
    let send = |cmd: u8| {
        let mut w = [0u8; 52];
        w[..4].copy_from_slice(&[0x06, 0xFF, 0xBB, cmd]);
        dev.write(&w).ok()?;
        sleep(Duration::from_millis(100));
        hid::read_until(dev, 20, 1000, |r| {
            r.len() >= 8 && r[0] == 0x06 && r[1] == 0xFF && r[2] == 0xBB && r[3] == cmd
        })
    };
    let level = send(0x02)?[7];
    let charging = send(0x03).map(|r| r[4] == 1).unwrap_or(false);
    Some((level.min(100), charging, false))
}

/// Cloud II Wireless (Kingston dongle).
fn cloud2_kingston(dev: &HidDevice) -> Option<(u8, bool, bool)> {
    let send = |cmd: u8| {
        // HeadsetControl first requests input report 0x06 and ignores the
        // result; hidapi's pure-Rust Windows backend has no call for that, so
        // we skip it.
        let mut w = [0u8; 62];
        w[..17].copy_from_slice(&[
            0x06, 0x00, 0x02, 0x00, 0x9A, 0x00, 0x00, 0x68, 0x4A, 0x8E, 0x0A, 0x00, 0x00, 0x00,
            0xBB, cmd, 0x00,
        ]);
        dev.write(&w).ok()?;
        sleep(Duration::from_millis(100));
        hid::read_until(dev, 64, 1000, |r| {
            r.len() >= 8 && r[0] == 0x0B && r[2] == 0xBB && r[3] == cmd
        })
    };
    let level = send(0x02)?[7];
    let charging = send(0x03).map(|r| r[4] == 1).unwrap_or(false);
    Some((level.min(100), charging, false))
}

/// Cloud III S Wireless: report 0x0C, opcode based.
fn cloud3s_wireless(dev: &HidDevice) -> Option<(u8, bool, bool)> {
    let query = |op: u8, size: usize| {
        let mut w = [0u8; 64];
        w[..6].copy_from_slice(&[0x0C, 0x02, 0x03, 0x01, 0x00, op]);
        hid::exchange(dev, &w, 64, 1000, |r| {
            r.len() >= 6 + size && r[0] == 0x0C && r[3] == 0x01 && r[5] == op
        })
    };
    if query(0x02, 1)?[6] != 0x02 {
        return None; // headset not connected
    }
    let level = query(0x06, 3)?[6];
    if level > 100 {
        return None;
    }
    let charging = query(0x48, 1).map(|r| r[6] == 0x01).unwrap_or(false);
    Some((level, charging, false))
}

/// Cloud Alpha 2 Wireless base station.
fn alpha2_wireless(dev: &HidDevice) -> Option<(u8, bool, bool)> {
    let query = |cmd: u8, sub: u8| {
        let mut w = [0u8; 64];
        w[0] = cmd;
        w[1] = sub;
        hid::exchange(dev, &w, 64, 1000, |r| {
            r.len() >= 8 && r[0] == cmd + 1 && r[1] == sub
        })
    };
    if query(0x52, 0x01)?[2] == 0x00 {
        return None; // headset not connected
    }
    let r = query(0x50, 0x02)?;
    if r[2] > 100 {
        return None;
    }
    Some((r[2], r[3] == 0x01, false))
}

/// Cloud Alpha Wireless: 0x21 0xBB <cmd>, value at [3].
fn alpha_wireless(dev: &HidDevice) -> Option<(u8, bool, bool)> {
    let send = |cmd: u8| {
        let mut w = [0u8; 31];
        w[..3].copy_from_slice(&[0x21, 0xBB, cmd]);
        hid::write_read(dev, &w, 31, 2000)
    };
    if send(0x03)?.get(3) == Some(&0x01) {
        return None; // headset not connected
    }
    let charging = send(0x0C).map(|r| r.get(3) == Some(&0x01)).unwrap_or(false);
    let level = *send(0x0B)?.get(3)?;
    Some((level.min(100), charging, false))
}

/// Cloud Flight: voltage based, polynomial estimate.
fn cloud_flight(dev: &HidDevice) -> Option<(u8, bool, bool)> {
    let mut w = [0u8; 20];
    w[..3].copy_from_slice(&[0x21, 0xFF, 0x05]);
    let r = hid::write_read(dev, &w, 20, 2000)?;
    if r.len() != 15 && r.len() != 20 {
        return None;
    }
    let mv = ((r[3] as u32) << 8) | r[4] as u32;
    if mv > 0x100B {
        return Some((100, true, true)); // charging; level unknown while charging
    }
    let v = mv as f64;
    let level = if mv <= 3648 {
        0.00125 * v
    } else if mv > 3975 {
        100.0
    } else {
        0.00000002547505 * v.powi(4) - 0.0003900299 * v.powi(3) + 2.238321 * v.powi(2)
            - 5706.256 * v
            + 5452299.0
    };
    Some((level.round().clamp(0.0, 100.0) as u8, false, true))
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out = Vec::new();
    let mut found = false;
    for m in MODELS {
        let list = hid::interfaces_for(api, m.vid, m.pids);
        if list.is_empty() {
            continue;
        }
        found = true;
        for info in hid::pick(&list, m.usage_page, m.usage, m.interface) {
            let Some(dev) = hid::open(api, info) else {
                continue;
            };
            hid::drain(&dev);
            if let Some((level, charging, approx)) = (m.read)(&dev) {
                out.push(Battery {
                    id: format!("hyperx:{:04x}:{:04x}", m.vid, info.product_id()),
                    name: m.name.to_string(),
                    level,
                    charging,
                    approx,
                    source: "HyperX",
                });
                break;
            }
        }
    }
    let count = out.len();
    (
        out,
        ProviderStatus {
            source: "HyperX",
            found_hardware: found,
            count,
        },
    )
}

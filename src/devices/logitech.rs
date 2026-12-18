//! Logitech wireless devices behind a Unifying, Bolt or Lightspeed receiver,
//! using HID++ 2.0. Battery features tried in order:
//! 0x1004 Unified Battery, 0x1000 Battery Status, 0x1001 Battery Voltage.

use super::{hid, Battery, ProviderStatus};
use hidapi::{HidApi, HidDevice};

const VID: u16 = 0x046D;
const SW_ID: u8 = 0x0A; // our software id, to tell our replies apart
const REPORT_LONG: u8 = 0x11;

enum Feature {
    NoResponse,
    Missing,
    Index(u8),
}

fn request(
    dev: &HidDevice,
    slot: u8,
    feature: u8,
    func: u8,
    args: &[u8],
    timeout: u64,
) -> Option<[u8; 16]> {
    let mut w = [0u8; 20];
    w[0] = REPORT_LONG;
    w[1] = slot;
    w[2] = feature;
    w[3] = (func << 4) | SW_ID;
    let n = args.len().min(16);
    w[4..4 + n].copy_from_slice(&args[..n]);
    let fsw = w[3];

    let mut error = false;
    let r = hid::exchange(dev, &w, 20, timeout, |x| {
        if x.len() < 20 || x[0] != REPORT_LONG || x[1] != slot {
            return false;
        }
        if x[2] == 0xFF && x[3] == feature {
            error = true; // HID++ error reply
            return true;
        }
        x[2] == feature && x[3] == fsw
    })?;
    if error {
        return None;
    }
    let mut p = [0u8; 16];
    p.copy_from_slice(&r[4..20]);
    Some(p)
}

fn get_feature(dev: &HidDevice, slot: u8, id: u16, timeout: u64) -> Feature {
    match request(dev, slot, 0, 0, &[(id >> 8) as u8, id as u8], timeout) {
        None => Feature::NoResponse,
        Some(r) if r[0] == 0 => Feature::Missing,
        Some(r) => Feature::Index(r[0]),
    }
}

const VOLT_TABLE: [(i32, i32); 13] = [
    (4186, 100),
    (4067, 90),
    (3989, 80),
    (3922, 70),
    (3859, 60),
    (3811, 50),
    (3778, 40),
    (3751, 30),
    (3717, 20),
    (3671, 10),
    (3646, 5),
    (3579, 2),
    (3500, 0),
];

fn volt_to_percent(mv: i32) -> u8 {
    if mv >= VOLT_TABLE[0].0 {
        return 100;
    }
    for i in 1..VOLT_TABLE.len() {
        let (v2, p2) = VOLT_TABLE[i];
        if mv >= v2 {
            let (v1, p1) = VOLT_TABLE[i - 1];
            return (p2 + (mv - v2) * (p1 - p2) / (v1 - v2)).clamp(0, 100) as u8;
        }
    }
    0
}

fn device_name(dev: &HidDevice, slot: u8) -> Option<String> {
    let Feature::Index(f) = get_feature(dev, slot, 0x0005, 400) else {
        return None;
    };
    let r = request(dev, slot, f, 0, &[], 400)?;
    let mut len = r[0] as usize;
    let mut bytes = Vec::new();
    while bytes.len() < len {
        let Some(r) = request(dev, slot, f, 1, &[bytes.len() as u8], 400) else {
            break;
        };
        let before = bytes.len();
        for &b in r.iter() {
            if bytes.len() >= len {
                break;
            }
            if b == 0 {
                len = bytes.len();
                break;
            }
            bytes.push(b);
        }
        if bytes.len() == before {
            break;
        }
    }
    let s = String::from_utf8_lossy(&bytes).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn read_slot(dev: &HidDevice, slot: u8) -> Option<Battery> {
    let mut level: Option<u8> = None;
    let mut charging = false;
    let mut approx = false;

    match get_feature(dev, slot, 0x1004, 250) {
        Feature::NoResponse => return None, // empty slot or device asleep
        Feature::Index(f) => {
            if let Some(r) = request(dev, slot, f, 1, &[], 500) {
                let (soc, flags) = (r[0], r[1]);
                charging = r[2] == 1 || r[2] == 2;
                if soc > 0 {
                    level = Some(soc.min(100));
                } else if flags != 0 {
                    approx = true;
                    level = Some(if flags & 8 != 0 {
                        100
                    } else if flags & 4 != 0 {
                        60
                    } else if flags & 2 != 0 {
                        20
                    } else {
                        5
                    });
                }
            }
        }
        Feature::Missing => {}
    }

    if level.is_none() {
        if let Feature::Index(f) = get_feature(dev, slot, 0x1000, 400) {
            if let Some(r) = request(dev, slot, f, 0, &[], 500) {
                if r[0] > 0 {
                    level = Some(r[0].min(100));
                    charging = (1..=4).contains(&r[2]);
                }
            }
        }
    }

    if level.is_none() {
        if let Feature::Index(f) = get_feature(dev, slot, 0x1001, 400) {
            if let Some(r) = request(dev, slot, f, 0, &[], 500) {
                let mv = ((r[0] as i32) << 8) | r[1] as i32;
                if mv > 0 {
                    level = Some(volt_to_percent(mv));
                    approx = true;
                    charging = r[2] & 0x80 != 0;
                }
            }
        }
    }

    let level = level?;
    let name = device_name(dev, slot).unwrap_or_else(|| format!("Logitech #{slot}"));
    Some(Battery {
        id: format!("logitech:{name}"),
        name,
        level,
        charging,
        approx,
        source: "Logitech",
    })
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out = Vec::new();
    // HID++ long-report interface: vendor usage page, 20-byte reports.
    // hidapi does not expose report lengths, so we take every vendor collection
    // and let the HID++ handshake decide.
    let receivers: Vec<_> = hid::interfaces(api, VID)
        .into_iter()
        .filter(|d| d.usage_page() >= 0xFF00 && (d.usage() == 0x0002 || d.usage() == 0x0602))
        .collect();

    for info in &receivers {
        let Some(dev) = hid::open(api, info) else {
            continue;
        };
        hid::drain(&dev);
        for slot in 1..=6u8 {
            if let Some(b) = read_slot(&dev, slot) {
                if !out.iter().any(|o: &Battery| o.id == b.id) {
                    out.push(b);
                }
            }
        }
    }

    let status = ProviderStatus {
        source: "Logitech",
        found_hardware: !receivers.is_empty(),
        count: out.len(),
    };
    (out, status)
}

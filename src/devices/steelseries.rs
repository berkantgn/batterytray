//! SteelSeries wireless headsets.
//! Protocol facts from HeadsetControl (https://github.com/Sapd/HeadsetControl).
//! Offsets follow hidapi conventions (report-id byte stripped when it is 0).

use super::{hid, map_percent, Battery, ProviderStatus};
use hidapi::{HidApi, HidDevice};

const VID: u16 = 0x1038;
const TIMEOUT: u64 = 2000;

type Reader = fn(&HidDevice, u16) -> Option<(u8, bool, bool)>; // (level, charging, approx)

struct Model {
    pids: &'static [u16],
    name: &'static str,
    usage_page: u16,
    usage: u16,
    interface: i32,
    read: Reader,
}

const NOVA_DISCRETE_PIDS: [u16; 6] = [0x2202, 0x2206, 0x220A, 0x223A, 0x227A, 0x22A4];

const MODELS: &[Model] = &[
    Model {
        pids: &[0x12B3, 0x12B6, 0x12D7, 0x12D5],
        name: "SteelSeries Arctis 1/7X/7P Wireless",
        usage_page: 0xFF43,
        usage: 0x0202,
        interface: 3,
        read: arctis_1,
    },
    Model {
        pids: &[0x1260, 0x12AD, 0x1252, 0x1280],
        name: "SteelSeries Arctis 7/Pro",
        usage_page: 0xFF43,
        usage: 0x0202,
        interface: 5,
        read: arctis_7,
    },
    Model {
        pids: &[0x220E, 0x2212, 0x2216, 0x2236],
        name: "SteelSeries Arctis 7+",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: arctis_7_plus,
    },
    Model {
        pids: &[0x12C2, 0x12C4],
        name: "SteelSeries Arctis 9",
        usage_page: 0,
        usage: 0,
        interface: 0,
        read: arctis_9,
    },
    Model {
        pids: &[0x230A],
        name: "SteelSeries Arctis GameBuds",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: gamebuds,
    },
    Model {
        pids: &[0x2269, 0x226D],
        name: "SteelSeries Arctis Nova 3P/3X Wireless",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: nova_5,
    },
    Model {
        pids: &[0x2232, 0x2253],
        name: "SteelSeries Arctis Nova 5/5X",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: nova_5,
    },
    Model {
        pids: &[
            0x2202, 0x22A1, 0x227E, 0x2206, 0x2258, 0x229E, 0x22AD, 0x223A, 0x22A9, 0x227A, 0x22A4,
            0x22A5,
        ],
        name: "SteelSeries Arctis Nova 7",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: nova_7,
    },
    Model {
        pids: &[0x220A, 0x22A7, 0x2298],
        name: "SteelSeries Arctis Nova 7P",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: nova_7,
    },
    Model {
        pids: &[0x2290],
        name: "SteelSeries Arctis Nova Pro Omni",
        usage_page: 0xFFC0,
        usage: 0x0001,
        interface: 3,
        read: nova_pro_omni,
    },
    Model {
        pids: &[0x12E0, 0x12E5],
        name: "SteelSeries Arctis Nova Pro Wireless",
        usage_page: 0,
        usage: 0,
        interface: 4,
        read: nova_pro_wireless,
    },
    Model {
        pids: &[0x1290],
        name: "SteelSeries Arctis Pro Wireless",
        usage_page: 0,
        usage: 0,
        interface: 0,
        read: arctis_pro_wireless,
    },
];

/// Nova family status read: write 00 B0, read up to 128 bytes.
fn nova_status(dev: &HidDevice) -> Option<Vec<u8>> {
    hid::write_read(dev, &[0x00, 0xB0], 128, TIMEOUT)
}

fn arctis_1(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let r = hid::write_read(dev, &[0x06, 0x12], 8, TIMEOUT)?;
    if r.len() < 4 || r[2] == 0x01 {
        return None; // offline
    }
    Some((r[3].min(100), false, false))
}

fn arctis_7(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let r = hid::write_read(dev, &[0x06, 0x18], 8, TIMEOUT)?;
    Some((r.get(2)?.to_owned().min(100), false, false))
}

fn arctis_7_plus(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let d = nova_status(dev)?;
    if d.len() < 4 || d[1] == 0x01 {
        return None;
    }
    Some((map_percent(d[2] as i32, 0, 4), d[3] == 0x01, true))
}

fn arctis_9(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let r = hid::write_read(dev, &[0x00, 0x20], 12, TIMEOUT)?;
    if r.len() < 5 {
        return None;
    }
    Some((map_percent(r[3] as i32, 0x64, 0x9A), r[4] == 0x01, false))
}

fn gamebuds(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let d = nova_status(dev)?;
    if d.len() <= 6 {
        return None;
    }
    let left = (d[3] == 0x03).then_some(d[5]);
    let right = (d[4] == 0x03).then_some(d[6]);
    let level = match (left, right) {
        (Some(l), Some(r)) => l.min(r),
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => return None, // both buds in the case
    };
    Some((level.min(100), false, false))
}

/// Nova 3P/3X Wireless and Nova 5/5X share the same status layout.
fn nova_5(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let d = nova_status(dev)?;
    if d.len() < 5 || d[1] == 0x02 {
        return None;
    }
    Some((d[3].min(100), d[4] == 0x01, false))
}

fn nova_7(dev: &HidDevice, pid: u16) -> Option<(u8, bool, bool)> {
    let d = nova_status(dev)?;
    if d.len() < 4 || d[3] == 0x00 {
        return None;
    }
    let charging = d[3] == 0x01 || d[3] == 0x02;
    if NOVA_DISCRETE_PIDS.contains(&pid) {
        Some((map_percent(d[2] as i32, 0, 4), charging, true))
    } else {
        Some((d[2].min(100), charging, false))
    }
}

fn nova_pro_omni(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let r = hid::exchange(dev, &[0x01, 0xB0], 128, TIMEOUT, |x| {
        x.len() >= 16 && x[0] == 0x01 && x[1] == 0xB0
    })?;
    if r[15] == 0x01 || r[6] > 100 {
        return None;
    }
    Some((r[6], r[15] == 0x02, false))
}

fn nova_pro_wireless(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let mut w = [0u8; 31];
    w[0] = 0x06;
    w[1] = 0xB0;
    let r = hid::write_read(dev, &w, 128, TIMEOUT)?;
    if r.len() < 16 || r[15] == 0x01 {
        return None;
    }
    Some((map_percent(r[6] as i32, 0, 8), r[15] == 0x02, true))
}

fn arctis_pro_wireless(dev: &HidDevice, _: u16) -> Option<(u8, bool, bool)> {
    let mut w = [0u8; 31];
    w[0] = 0x41;
    w[1] = 0xAA;
    let s = hid::write_read(dev, &w, 2, TIMEOUT)?;
    if s.first() == Some(&0x02) {
        return None; // offline
    }
    w[0] = 0x40;
    let b = hid::write_read(dev, &w, 1, TIMEOUT)?;
    Some((map_percent(*b.first()? as i32, 0, 4), false, true))
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out = Vec::new();
    let mut found = false;
    for m in MODELS {
        let list = hid::interfaces_for(api, VID, m.pids);
        if list.is_empty() {
            continue;
        }
        found = true;
        for info in hid::pick(&list, m.usage_page, m.usage, m.interface) {
            let Some(dev) = hid::open(api, info) else {
                continue;
            };
            hid::drain(&dev);
            let pid = info.product_id();
            if let Some((level, charging, approx)) = (m.read)(&dev, pid) {
                out.push(Battery {
                    id: format!("steelseries:{VID:04x}:{pid:04x}"),
                    name: m.name.to_string(),
                    level,
                    charging,
                    approx,
                    source: "SteelSeries",
                });
                break;
            }
        }
    }
    let count = out.len();
    (
        out,
        ProviderStatus {
            source: "SteelSeries",
            found_hardware: found,
            count,
        },
    )
}

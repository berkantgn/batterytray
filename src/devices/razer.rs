//! Razer wireless mice and keyboards.
//! Protocol facts from the OpenRazer project (https://github.com/openrazer/openrazer):
//! 90-byte feature report, command class 0x07, id 0x80 = battery (0-255),
//! id 0x84 = charging. Each model expects a particular "transaction id".

use super::{hid, Battery, ProviderStatus};
use hidapi::{HidApi, HidDevice};
use std::thread::sleep;
use std::time::Duration;

const VID: u16 = 0x1532;
const REPORT_LEN: usize = 90;

/// (product id, name, transaction id) for devices OpenRazer reads a battery from.
const DEVICES: &[(u16, &str, Option<u8>)] = &[
    (0x001F, "Razer Naga Epic", Some(0xFF)),
    (0x0024, "Razer Mamba 2012 Wired", Some(0xFF)),
    (0x0025, "Razer Mamba 2012 Wireless", Some(0xFF)),
    (0x0032, "Razer Ouroboros", Some(0xFF)),
    (0x003E, "Razer Naga Epic Chroma", Some(0xFF)),
    (0x003F, "Razer Naga Epic Chroma Dock", Some(0xFF)),
    (0x0044, "Razer Mamba Wired", Some(0xFF)),
    (0x0045, "Razer Mamba Wireless", Some(0xFF)),
    (0x0059, "Razer Lancehead Wired", Some(0x3F)),
    (0x005A, "Razer Lancehead Wireless", Some(0x3F)),
    (0x0060, "Razer Lancehead TE Wired", None),
    (0x0062, "Razer Atheris Receiver", Some(0x1F)),
    (0x006F, "Razer Lancehead Wireless Receiver", Some(0x1F)),
    (0x0070, "Razer Lancehead Wireless Wired", Some(0x1F)),
    (0x0072, "Razer Mamba Wireless Receiver", Some(0x3F)),
    (0x0073, "Razer Mamba Wireless Wired", Some(0x3F)),
    (0x0077, "Razer Pro Click Receiver", Some(0x1F)),
    (0x0078, "Razer Viper", None),
    (0x007A, "Razer Viper Ultimate Wired", Some(0xFF)),
    (0x007B, "Razer Viper Ultimate Wireless", Some(0xFF)),
    (0x007C, "Razer Deathadder V2 Pro Wired", Some(0x3F)),
    (0x007D, "Razer Deathadder V2 Pro Wireless", Some(0x3F)),
    (0x0080, "Razer Pro Click Wired", Some(0x1F)),
    (0x0083, "Razer Basilisk X Hyperspeed", Some(0xFF)),
    (0x0086, "Razer Basilisk Ultimate Wired", Some(0x1F)),
    (0x0088, "Razer Basilisk Ultimate Receiver", Some(0x1F)),
    (0x008A, "Razer Viper Mini", None),
    (0x008F, "Razer Naga Pro Wired", Some(0x1F)),
    (0x0090, "Razer Naga Pro Wireless", Some(0x1F)),
    (0x0094, "Razer Orochi V2 Receiver", Some(0x1F)),
    (0x0095, "Razer Orochi V2 Bluetooth", Some(0x1F)),
    (0x009A, "Razer Pro Click Mini Receiver", Some(0x1F)),
    (0x009C, "Razer Deathadder V2 X Hyperspeed", Some(0x1F)),
    (0x009E, "Razer Viper Mini SE Wired", Some(0x1F)),
    (0x009F, "Razer Viper Mini SE Wireless", Some(0x1F)),
    (0x00A5, "Razer Viper V2 Pro Wired", Some(0x1F)),
    (0x00A6, "Razer Viper V2 Pro Wireless", Some(0x1F)),
    (0x00A7, "Razer Naga V2 Pro Wired", Some(0x1F)),
    (0x00A8, "Razer Naga V2 Pro Wireless", Some(0x1F)),
    (0x00AA, "Razer Basilisk V3 Pro Wired", Some(0x1F)),
    (0x00AB, "Razer Basilisk V3 Pro Wireless", Some(0x1F)),
    (0x00AF, "Razer Cobra Pro Wired", Some(0x1F)),
    (0x00B0, "Razer Cobra Pro Wireless", Some(0x1F)),
    (0x00B3, "Razer Hyperpolling Wireless Dongle", Some(0x1F)),
    (0x00B4, "Razer Naga V2 Hyperspeed Receiver", Some(0x1F)),
    (0x00B6, "Razer Deathadder V3 Pro Wired", Some(0x1F)),
    (0x00B7, "Razer Deathadder V3 Pro Wireless", Some(0x1F)),
    (0x00B8, "Razer Viper V3 Hyperspeed", Some(0x1F)),
    (0x00B9, "Razer Basilisk V3 X Hyperspeed", Some(0x1F)),
    (0x00BE, "Razer Deathadder V4 Pro Wired", Some(0x1F)),
    (0x00BF, "Razer Deathadder V4 Pro Wireless", Some(0x1F)),
    (0x00C0, "Razer Viper V3 Pro Wired", Some(0x1F)),
    (0x00C1, "Razer Viper V3 Pro Wireless", Some(0x1F)),
    (0x00C2, "Razer Deathadder V3 Pro Wired Alt", Some(0x1F)),
    (0x00C3, "Razer Deathadder V3 Pro Wireless Alt", Some(0x1F)),
    (0x00C4, "Razer Deathadder V3 Hyperspeed Wired", Some(0x1F)),
    (
        0x00C5,
        "Razer Deathadder V3 Hyperspeed Wireless",
        Some(0x1F),
    ),
    (
        0x00C7,
        "Razer Pro Click V2 Vertical Edition Wired",
        Some(0x1F),
    ),
    (
        0x00C8,
        "Razer Pro Click V2 Vertical Edition Wireless",
        Some(0x1F),
    ),
    (0x00CC, "Razer Basilisk V3 Pro 35K Wired", Some(0x1F)),
    (0x00CD, "Razer Basilisk V3 Pro 35K Wireless", Some(0x1F)),
    (0x00D0, "Razer Pro Click V2 Wired", Some(0x1F)),
    (0x00D1, "Razer Pro Click V2 Wireless", Some(0x1F)),
    (0x00D3, "Razer Basilisk Mobile Wired", Some(0x1F)),
    (0x00D4, "Razer Basilisk Mobile Receiver", Some(0x1F)),
    (
        0x00D6,
        "Razer Basilisk V3 Pro 35K Phantom Green Edition Wired",
        Some(0x1F),
    ),
    (
        0x00D7,
        "Razer Basilisk V3 Pro 35K Phantom Green Edition Wireless",
        Some(0x1F),
    ),
    (0x00DA, "Razer Cobra Hyperspeed Wired", Some(0x1F)),
    (0x00DB, "Razer Cobra Hyperspeed Wireless", Some(0x1F)),
    (0x00DE, "Razer Viper V3 Pro SE Wired", Some(0x1F)),
    (0x00DF, "Razer Viper V3 Pro SE Wireless", Some(0x1F)),
    (0x00E0, "Razer Orochi V2 2026 Receiver", Some(0x1F)),
    (0x00E5, "Razer Viper V4 Pro Wired", Some(0x1F)),
    (0x00E6, "Razer Viper V4 Pro Wireless", Some(0x1F)),
    (0x0258, "Razer Blackwidow V3 Mini Hyperspeed Wired", None),
    (0x025A, "Razer Blackwidow V3 Pro Wired", None),
    (0x025C, "Razer Blackwidow V3 Pro Wireless", None),
    (0x0271, "Razer Blackwidow V3 Mini Hyperspeed Wireless", None),
    (0x0290, "Razer Deathstalker V2 Pro Wireless", None),
    (0x0292, "Razer Deathstalker V2 Pro Wired", None),
    (0x0296, "Razer Deathstalker V2 Pro TKL Wireless", None),
    (0x0298, "Razer Deathstalker V2 Pro TKL Wired", None),
    (0x02B9, "Razer Blackwidow V4 Mini Hyperspeed Wired", None),
    (0x02BA, "Razer Blackwidow V4 Mini Hyperspeed Wireless", None),
    (0x02CD, "Razer Joro", None),
    (
        0x02D2,
        "Razer Blackwidow V4 Low Profile Tenkeyless Hyperspeed Wireless",
        None,
    ),
    (
        0x02D4,
        "Razer Blackwidow V4 Low Profile Tenkeyless Hyperspeed Wired",
        None,
    ),
    (
        0x02D5,
        "Razer Blackwidow V4 Tenkeyless Hyperspeed Wireless",
        None,
    ),
    (
        0x02D7,
        "Razer Blackwidow V4 Tenkeyless Hyperspeed Wired",
        None,
    ),
];

const FALLBACK_TIDS: [u8; 4] = [0x1F, 0x3F, 0xFF, 0x9F];

fn build(tid: u8, class: u8, id: u8, size: u8) -> [u8; REPORT_LEN + 1] {
    let mut buf = [0u8; REPORT_LEN + 1]; // [0] = report id 0
    let r = &mut buf[1..];
    r[1] = tid;
    r[5] = size;
    r[6] = class;
    r[7] = id;
    let crc = r[2..88].iter().fold(0u8, |a, b| a ^ b);
    r[88] = crc;
    buf
}

/// Sends a command and returns the 80 argument bytes of a successful reply.
fn command(dev: &HidDevice, tid: u8, class: u8, id: u8, size: u8) -> Option<[u8; 80]> {
    let req = build(tid, class, id, size);
    dev.send_feature_report(&req).ok()?;
    for _ in 0..6 {
        sleep(Duration::from_millis(30));
        let mut resp = [0u8; REPORT_LEN + 1];
        let n = dev.get_feature_report(&mut resp).ok()?;
        if n < REPORT_LEN {
            return None;
        }
        let r = &resp[1..];
        match r[0] {
            0x01 => continue, // busy
            0x02 if r[6] == class && r[7] == id => {
                let mut args = [0u8; 80];
                args.copy_from_slice(&r[8..88]);
                return Some(args);
            }
            _ => return None, // failure, timeout or not supported
        }
    }
    None
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out: Vec<Battery> = Vec::new();
    let pids: Vec<u16> = DEVICES.iter().map(|d| d.0).collect();
    let list = hid::interfaces_for(api, VID, &pids);

    for info in &list {
        let pid = info.product_id();
        let id = format!("razer:{VID:04x}:{pid:04x}");
        if out.iter().any(|o| o.id == id) {
            continue;
        }
        let Some(&(_, name, tid)) = DEVICES.iter().find(|d| d.0 == pid) else {
            continue;
        };
        let Some(dev) = hid::open(api, info) else {
            continue;
        };

        let mut tids: Vec<u8> = tid.into_iter().collect();
        tids.extend(FALLBACK_TIDS.iter().filter(|t| Some(**t) != tid));

        for t in tids {
            if let Some(args) = command(&dev, t, 0x07, 0x80, 0x02) {
                let level = ((args[1] as u32 * 100 + 127) / 255) as u8;
                let charging = command(&dev, t, 0x07, 0x84, 0x02)
                    .map(|a| a[1] == 1)
                    .unwrap_or(false);
                out.push(Battery {
                    id: id.clone(),
                    name: name.to_string(),
                    level,
                    charging,
                    approx: false,
                    source: "Razer",
                });
                break;
            }
        }
    }

    let status = ProviderStatus {
        source: "Razer",
        found_hardware: !list.is_empty(),
        count: out.len(),
    };
    (out, status)
}

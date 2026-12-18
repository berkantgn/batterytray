//! Corsair wireless devices without iCUE.
//! Protocol facts from the ckb-next project (https://github.com/ckb-next/ckb-next):
//!  - Bragi (newer devices, Slipstream receivers): GET property 0x0F = battery
//!    in tenths of a percent, 0x10 = status (1 = charging), 0x36 = bitfield of
//!    devices paired to a receiver, 0x12 = product id.
//!  - NXP (older wireless devices): GET field 0x50 = battery step 0..4.
//!
//! hidapi strips the leading report-id byte on reads, so reply offsets below
//! start at the Corsair packet itself.

use super::{hid, Battery, ProviderStatus};
use hidapi::{HidApi, HidDevice};

const VID: u16 = 0x1B1C;
const BRAGI_MAGIC: u8 = 0x08;
const BRAGI_GET: u8 = 0x02;
const PROP_BATTERY_LEVEL: u8 = 0x0F;
const PROP_BATTERY_STATUS: u8 = 0x10;
const PROP_PID: u8 = 0x12;
const PROP_SUBDEVICES: u8 = 0x36;
const NXP_LEVELS: [u8; 5] = [0, 15, 30, 50, 100];

enum Reply {
    None,
    Error,
    Value(u32),
}

fn bragi_get(dev: &HidDevice, child: u8, prop: u8) -> Reply {
    let mut w = vec![0u8; 65];
    w[1] = BRAGI_MAGIC | child;
    w[2] = BRAGI_GET;
    w[3] = prop;
    match hid::exchange(dev, &w, 64, 400, |x| {
        x.len() >= 6 && x[1] == BRAGI_GET && (x[0] & 0x07) == child
    }) {
        None => Reply::None,
        Some(r) if r[2] != 0 => Reply::Error,
        Some(r) => Reply::Value(r[3] as u32 | (r[4] as u32) << 8 | (r[5] as u32) << 16),
    }
}

fn read_bragi(dev: &HidDevice, child: u8, product: &str, pid: u16) -> Option<Battery> {
    let Reply::Value(raw) = bragi_get(dev, child, PROP_BATTERY_LEVEL) else {
        return None;
    };
    let level = ((raw as f32 / 10.0).round() as u32).min(100) as u8;
    let charging = matches!(bragi_get(dev, child, PROP_BATTERY_STATUS), Reply::Value(1));

    let (id, name) = if child > 0 {
        let sub_pid = match bragi_get(dev, child, PROP_PID) {
            Reply::Value(v) => (v & 0xFFFF) as u16,
            _ => 0,
        };
        (
            format!("corsair:{VID:04x}:{sub_pid:04x}"),
            format!("Corsair (PID {sub_pid:04X})"),
        )
    } else {
        (format!("corsair:{VID:04x}:{pid:04x}"), product.to_string())
    };
    Some(Battery {
        id,
        name,
        level,
        charging,
        approx: false,
        source: "Corsair",
    })
}

/// None: this interface does not speak Bragi.
fn try_bragi(dev: &HidDevice, product: &str, pid: u16) -> Option<Vec<Battery>> {
    match bragi_get(dev, 0, PROP_SUBDEVICES) {
        // No reply to the receiver question: maybe a device on a cable.
        Reply::None => read_bragi(dev, 0, product, pid).map(|b| vec![b]),
        // A receiver: bits 1-7 are paired devices.
        Reply::Value(bits) => Some(
            (1..8u8)
                .filter(|i| (bits >> i) & 1 == 1)
                .filter_map(|i| read_bragi(dev, i, product, pid))
                .collect(),
        ),
        // Not a receiver, the device itself.
        Reply::Error => Some(read_bragi(dev, 0, product, pid).into_iter().collect()),
    }
}

fn try_nxp(dev: &HidDevice, product: &str, pid: u16) -> Option<Battery> {
    let mut w = vec![0u8; 65];
    w[1] = 0x0E; // CMD_GET
    w[2] = 0x50; // FIELD_BATTERY
    let r = hid::exchange(dev, &w, 64, 400, |x| {
        x.len() >= 6 && x[0] == 0x0E && x[1] == 0x50
    })?;
    let level = *NXP_LEVELS.get(r[4] as usize)?;
    Some(Battery {
        id: format!("corsair:{VID:04x}:{pid:04x}"),
        name: product.to_string(),
        level,
        charging: r[5] == 2,
        approx: true,
        source: "Corsair",
    })
}

pub fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus) {
    let mut out: Vec<Battery> = Vec::new();
    let candidates: Vec<_> = hid::interfaces(api, VID)
        .into_iter()
        .filter(|d| d.usage_page() >= 0xFF00)
        .collect();

    for info in &candidates {
        let Some(dev) = hid::open(api, info) else {
            continue;
        };
        hid::drain(&dev);
        let product = info
            .product_string()
            .unwrap_or("Corsair")
            .trim()
            .to_string();
        let pid = info.product_id();
        let found = try_bragi(&dev, &product, pid)
            .unwrap_or_else(|| try_nxp(&dev, &product, pid).into_iter().collect());
        for b in found {
            if !out.iter().any(|o| o.id == b.id) {
                out.push(b);
            }
        }
    }

    let status = ProviderStatus {
        source: "Corsair",
        found_hardware: !candidates.is_empty(),
        count: out.len(),
    };
    (out, status)
}

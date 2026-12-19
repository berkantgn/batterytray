//! AirPods and Beats. Windows does not store their battery level, but the
//! earbuds broadcast it in Bluetooth LE advertisements: manufacturer data with
//! company id 0x004C, message type 0x07 ("proximity pairing"). Layout from the
//! furiousMAC continuity research (https://github.com/furiousMAC/continuity)
//! and OpenPods (https://github.com/adolfintel/OpenPods), byte 0 = message type:
//!   1     length (0x19)
//!   3-4   model, big-endian (0x0E20 = AirPods Pro)
//!   5     status; bit 0x20 clear = left and right are swapped ("flipped")
//!   6     battery: low nibble left, high nibble right (swapped when flipped);
//!         single-battery models use the low nibble
//!   7     high nibble: charging flags left 0x10, right 0x20, case 0x40 (left
//!         and right swapped when flipped); low nibble: case battery
//! A battery nibble of 0..10 means 0..100% in 10% steps, 15 = not connected.
//!
//! Any nearby Apple earbuds broadcast this, and the address is random, so the
//! user's own pair cannot be told apart for certain. Like OpenPods, only strong
//! signals (-60 dBm or better) count, and scanning only starts when Windows has
//! AirPods or Beats paired.

use super::Battery;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::Ref;
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;

const APPLE: u16 = 0x004C;
const PROXIMITY_PAIRING: u8 = 0x07;
const MIN_RSSI: i16 = -60;
/// Advertisements older than this are ignored (earbuds in a closed case or
/// out of range stop broadcasting).
const MAX_AGE: Duration = Duration::from_secs(120);

/// (model, name, has separate left/right batteries).
const MODELS: &[(u16, &str, bool)] = &[
    (0x0220, "AirPods", true),
    (0x0F20, "AirPods (2nd gen)", true),
    (0x1320, "AirPods (3rd gen)", true),
    (0x0E20, "AirPods Pro", true),
    (0x1420, "AirPods Pro 2", true),
    (0x2420, "AirPods Pro 2", true),
    (0x2720, "AirPods Pro 3", true),
    (0x0A20, "AirPods Max", false),
    (0x0B20, "Powerbeats Pro", true),
    (0x0320, "Powerbeats3", false),
    (0x0520, "BeatsX", false),
    (0x1020, "Beats Flex", false),
    (0x0620, "Beats Solo3", false),
    (0x0920, "Beats Studio3", false),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub model: u16,
    pub level: u8,
    pub charging: bool,
}

fn nibble_percent(n: u8) -> Option<u8> {
    match n {
        0..=9 => Some(n * 10 + 5),
        10 => Some(100),
        _ => None,
    }
}

fn model_info(model: u16) -> (&'static str, bool) {
    MODELS
        .iter()
        .find(|m| m.0 == model)
        .map(|m| (m.1, m.2))
        .unwrap_or(("AirPods", true))
}

/// Decodes manufacturer data (without the company id). For earbuds the level
/// is the lower of the two buds that are out of the case; charging means every
/// bud that reports a level is charging.
pub fn parse(d: &[u8]) -> Option<Reading> {
    if d.len() < 8 || d[0] != PROXIMITY_PAIRING || d[1] as usize + 2 > d.len() {
        return None;
    }
    let model = (d[3] as u16) << 8 | d[4] as u16;
    let flipped = d[5] & 0x20 == 0;
    let (lo, hi) = (d[6] & 0x0F, d[6] >> 4);
    let flags = d[7] >> 4;
    let (_, earbuds) = model_info(model);
    if !earbuds {
        let level = nibble_percent(lo)?;
        return Some(Reading {
            model,
            level,
            charging: flags & 0x03 != 0,
        });
    }
    let (left, right, left_chg, right_chg) = if flipped {
        (hi, lo, flags & 0x02 != 0, flags & 0x01 != 0)
    } else {
        (lo, hi, flags & 0x01 != 0, flags & 0x02 != 0)
    };
    let buds: Vec<(u8, bool)> = [(left, left_chg), (right, right_chg)]
        .into_iter()
        .filter_map(|(n, c)| nibble_percent(n).map(|p| (p, c)))
        .collect();
    let level = buds.iter().map(|b| b.0).min()?;
    Some(Reading {
        model,
        level,
        charging: buds.iter().all(|b| b.1),
    })
}

struct Seen {
    reading: Reading,
    rssi: i16,
    at: Instant,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
static WATCHER: OnceLock<Option<BluetoothLEAdvertisementWatcher>> = OnceLock::new();

fn on_advert(args: &BluetoothLEAdvertisementReceivedEventArgs) -> windows::core::Result<()> {
    let rssi = args.RawSignalStrengthInDBm()?;
    if rssi < MIN_RSSI {
        return Ok(());
    }
    let list = args.Advertisement()?.ManufacturerData()?;
    for i in 0..list.Size()? {
        let m = list.GetAt(i)?;
        if m.CompanyId()? != APPLE {
            continue;
        }
        let buf = m.Data()?;
        let mut bytes = vec![0u8; buf.Length()? as usize];
        DataReader::FromBuffer(&buf)?.ReadBytes(&mut bytes)?;
        if let Some(reading) = parse(&bytes) {
            let mut seen = SEEN.lock().unwrap();
            seen.retain(|s| s.reading.model != reading.model);
            seen.push(Seen {
                reading,
                rssi,
                at: Instant::now(),
            });
        }
    }
    Ok(())
}

fn start_watcher() -> Option<BluetoothLEAdvertisementWatcher> {
    unsafe {
        // The worker thread has no apartment yet; harmless if it already has one.
        windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32,
        );
    }
    let w = BluetoothLEAdvertisementWatcher::new().ok()?;
    w.SetScanningMode(BluetoothLEScanningMode::Passive).ok()?;
    w.Received(&TypedEventHandler::new(
        |_: Ref<BluetoothLEAdvertisementWatcher>, args: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            if let Ok(a) = args.ok() {
                let _ = on_advert(a);
            }
            Ok(())
        },
    ))
    .ok()?;
    w.Start().ok()?;
    Some(w)
}

fn is_apple_audio(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("airpods") || n.contains("beats")
}

/// `paired`: names of the Bluetooth devices Windows knows.
pub fn read(paired: &[String]) -> Vec<Battery> {
    let apple: Vec<&String> = paired.iter().filter(|n| is_apple_audio(n)).collect();
    if apple.is_empty() {
        return Vec::new();
    }
    if WATCHER.get_or_init(start_watcher).is_none() {
        return Vec::new();
    }
    let seen = SEEN.lock().unwrap();
    let mut fresh: Vec<&Seen> = seen.iter().filter(|s| s.at.elapsed() <= MAX_AGE).collect();
    fresh.sort_by_key(|s| -s.rssi);
    fresh
        .iter()
        .map(|s| {
            let (model_name, _) = model_info(s.reading.model);
            // With a single paired Apple device, use the name the user gave it.
            let name = if apple.len() == 1 {
                apple[0].clone()
            } else {
                model_name.to_string()
            };
            Battery {
                id: format!("apple:{:04x}", s.reading.model),
                name,
                level: s.reading.level,
                charging: s.reading.charging,
                approx: true,
                source: "Apple",
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advert(model: u16, status: u8, batt: u8, chg: u8) -> Vec<u8> {
        let mut d = vec![0u8; 27];
        d[0] = 0x07;
        d[1] = 0x19;
        d[2] = 0x01;
        d[3] = (model >> 8) as u8;
        d[4] = model as u8;
        d[5] = status;
        d[6] = batt;
        d[7] = chg;
        d
    }

    #[test]
    fn earbuds_lowest_bud() {
        // not flipped: left = low nibble 8 (85%), right = high nibble 6 (65%)
        let r = parse(&advert(0x0E20, 0x20, 0x68, 0x05)).unwrap();
        assert_eq!((r.model, r.level, r.charging), (0x0E20, 65, false));
    }

    #[test]
    fn flipped_and_charging() {
        // flipped: left = high nibble, right = low; right bud in case (15)
        let r = parse(&advert(0x1420, 0x00, 0x7F, 0x20)).unwrap();
        assert_eq!((r.level, r.charging), (75, true));
    }

    #[test]
    fn both_buds_missing() {
        assert_eq!(parse(&advert(0x0E20, 0x20, 0xFF, 0x00)), None);
    }

    #[test]
    fn single_battery_model() {
        let r = parse(&advert(0x0A20, 0x20, 0x0A, 0x10)).unwrap();
        assert_eq!((r.level, r.charging), (100, true));
    }

    #[test]
    fn rejects_other_messages() {
        let mut d = advert(0x0E20, 0x20, 0x55, 0);
        d[0] = 0x10;
        assert_eq!(parse(&d), None);
        assert_eq!(parse(&[0x07, 0x19]), None);
    }
}

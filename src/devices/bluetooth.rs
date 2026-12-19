//! Bluetooth devices, using the battery level Windows already stores per
//! device (DEVPKEY_Bluetooth_Battery). If Windows' Bluetooth settings page
//! shows a percentage, this shows it too.

use super::Battery;
use std::ptr::null;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Properties::DEVPROPKEY;

const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};
const DEVPKEY_DEVICE_FRIENDLYNAME: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0),
    pid: 14,
};

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

unsafe fn get_property(
    set: HDEVINFO,
    info: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
    buf: &mut [u8],
) -> Option<usize> {
    let mut ty = 0u32;
    let mut size = 0u32;
    let ok = SetupDiGetDevicePropertyW(
        set,
        info,
        key,
        &mut ty,
        buf.as_mut_ptr(),
        buf.len() as u32,
        &mut size,
        0,
    );
    (ok != 0).then_some(size as usize)
}

/// Strips service suffixes Windows adds to headset entries.
fn clean_name(name: &str) -> String {
    let mut n = name.trim().to_string();
    for suffix in [
        " Hands-Free AG Audio",
        " Hands-Free AG",
        " Hands-Free Audio",
        " Hands-Free",
        " Avrcp Transport",
        " Stereo",
    ] {
        if let Some(stripped) = n.strip_suffix(suffix) {
            n = stripped.trim().to_string();
        }
    }
    n
}

/// Every Bluetooth device Windows lists as present: (name, battery level if
/// Windows has one).
fn scan() -> Vec<(String, Option<u8>)> {
    let mut out: Vec<(String, Option<u8>)> = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(
            null(),
            null(),
            std::ptr::null_mut(),
            DIGCF_ALLCLASSES | DIGCF_PRESENT,
        );
        if set as isize == -1 || set as isize == 0 {
            return out;
        }
        let mut index = 0u32;
        loop {
            let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, index, &mut info) == 0 {
                break;
            }
            index += 1;

            let mut id_buf = [0u16; 512];
            let mut needed = 0u32;
            if SetupDiGetDeviceInstanceIdW(
                set,
                &info,
                id_buf.as_mut_ptr(),
                id_buf.len() as u32,
                &mut needed,
            ) == 0
            {
                continue;
            }
            let instance = wide_to_string(&id_buf).to_uppercase();
            if !(instance.starts_with("BTHENUM\\")
                || instance.starts_with("BTHLE\\")
                || instance.starts_with("BTHLEDEVICE\\"))
            {
                continue;
            }

            let mut val = [0u8; 4];
            let level = get_property(set, &info, &DEVPKEY_BLUETOOTH_BATTERY, &mut val)
                .filter(|&n| n >= 1)
                .map(|_| val[0].min(100));

            let mut name_buf = [0u8; 512];
            let Some(_) = get_property(set, &info, &DEVPKEY_DEVICE_FRIENDLYNAME, &mut name_buf)
            else {
                continue;
            };
            let wide: Vec<u16> = name_buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let name = clean_name(&wide_to_string(&wide));
            if name.is_empty() {
                continue;
            }
            out.push((name, level));
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// Names of all present Bluetooth devices, with or without a battery level.
pub fn paired_names() -> Vec<String> {
    let mut names: Vec<String> = scan().into_iter().map(|(n, _)| n).collect();
    names.sort();
    names.dedup();
    names
}

pub fn read() -> Vec<Battery> {
    let mut out: Vec<Battery> = Vec::new();
    for (name, level) in scan() {
        let Some(level) = level else {
            continue;
        };
        let id = format!("bt:{name}");
        if out.iter().any(|b| b.id == id) {
            continue;
        }
        out.push(Battery {
            id,
            name,
            level,
            charging: false,
            approx: false,
            source: "Bluetooth",
        });
    }
    out
}

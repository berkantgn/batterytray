//! Xbox controllers (Xbox Wireless Adapter, Bluetooth or USB) through XInput,
//! Microsoft's documented API: XInputGetBatteryInformation reports one of four
//! coarse levels (empty / low / medium / full), so the percentage is an estimate.

use super::{Battery, ProviderStatus};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::UI::Input::XboxController::*;

/// Shown percentage for XInput's empty / low / medium / full.
const LEVELS: [u8; 4] = [5, 20, 60, 100];

/// Maps XInput's battery type and level to a percentage. None = no battery
/// to show (disconnected or wired).
pub fn level(battery_type: u8, battery_level: u8) -> Option<u8> {
    match battery_type as u32 {
        t if t == BATTERY_TYPE_DISCONNECTED as u32 || t == BATTERY_TYPE_WIRED as u32 => None,
        _ => LEVELS.get(battery_level as usize).copied(),
    }
}

pub fn read() -> (Vec<Battery>, ProviderStatus) {
    let mut out = Vec::new();
    let mut connected = 0;
    for user in 0..XUSER_MAX_COUNT {
        let mut info = XINPUT_BATTERY_INFORMATION {
            BatteryType: 0,
            BatteryLevel: 0,
        };
        let ok = unsafe { XInputGetBatteryInformation(user, BATTERY_DEVTYPE_GAMEPAD, &mut info) };
        if ok != ERROR_SUCCESS || info.BatteryType == BATTERY_TYPE_DISCONNECTED {
            continue;
        }
        connected += 1;
        let Some(level) = level(info.BatteryType, info.BatteryLevel) else {
            continue;
        };
        out.push(Battery {
            id: format!("xbox:{user}"),
            name: if user == 0 {
                "Xbox Controller".to_string()
            } else {
                format!("Xbox Controller {}", user + 1)
            },
            level,
            charging: false,
            approx: true,
            source: "Xbox",
        });
    }
    let status = ProviderStatus {
        source: "Xbox",
        found_hardware: connected > 0,
        count: out.len(),
    };
    (out, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_levels() {
        let alkaline = BATTERY_TYPE_ALKALINE as u8;
        assert_eq!(level(alkaline, BATTERY_LEVEL_EMPTY as u8), Some(5));
        assert_eq!(level(alkaline, BATTERY_LEVEL_LOW as u8), Some(20));
        assert_eq!(level(alkaline, BATTERY_LEVEL_MEDIUM as u8), Some(60));
        assert_eq!(level(alkaline, BATTERY_LEVEL_FULL as u8), Some(100));
        assert_eq!(level(BATTERY_TYPE_WIRED as u8, BATTERY_LEVEL_FULL as u8), None);
    }
}

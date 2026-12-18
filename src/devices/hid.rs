//! Small helpers around hidapi used by all vendor modules.

use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::time::{Duration, Instant};

/// All HID interfaces of a vendor.
pub fn interfaces(api: &HidApi, vid: u16) -> Vec<&DeviceInfo> {
    api.device_list().filter(|d| d.vendor_id() == vid).collect()
}

/// Interfaces of a vendor whose product id is in `pids`.
pub fn interfaces_for<'a>(api: &'a HidApi, vid: u16, pids: &[u16]) -> Vec<&'a DeviceInfo> {
    api.device_list()
        .filter(|d| d.vendor_id() == vid && pids.contains(&d.product_id()))
        .collect()
}

/// Picks the interfaces to try for a device, in the same order HeadsetControl
/// does: exact usage page/usage match first, then interface number. Unlike
/// HeadsetControl we return every candidate, because on Windows one physical
/// interface shows up as several collections and the first is not always the
/// one that answers.
pub fn pick<'a>(
    list: &[&'a DeviceInfo],
    usage_page: u16,
    usage: u16,
    interface: i32,
) -> Vec<&'a DeviceInfo> {
    let mut out: Vec<&DeviceInfo> = Vec::new();
    if usage_page != 0 && usage != 0 {
        out.extend(
            list.iter()
                .filter(|d| d.usage_page() == usage_page && d.usage() == usage)
                .copied(),
        );
    }
    for d in list {
        if (interface == 0 || d.interface_number() == interface)
            && !out.iter().any(|o| o.path() == d.path())
        {
            out.push(d);
        }
    }
    out
}

pub fn open(api: &HidApi, info: &DeviceInfo) -> Option<HidDevice> {
    api.open_path(info.path()).ok()
}

/// Reads input reports until `matches` accepts one or the timeout passes.
pub fn read_until(
    dev: &HidDevice,
    buf_len: usize,
    timeout_ms: u64,
    mut matches: impl FnMut(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let end = Instant::now() + Duration::from_millis(timeout_ms);
    let mut buf = vec![0u8; buf_len];
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        buf.fill(0);
        match dev.read_timeout(&mut buf, left.as_millis().max(1) as i32) {
            Ok(0) => continue,
            Ok(n) => {
                if matches(&buf[..n]) {
                    buf.truncate(n);
                    return Some(buf);
                }
            }
            Err(_) => return None,
        }
    }
}

/// Writes a report and waits for a matching reply.
pub fn exchange(
    dev: &HidDevice,
    request: &[u8],
    buf_len: usize,
    timeout_ms: u64,
    matches: impl FnMut(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    dev.write(request).ok()?;
    read_until(dev, buf_len, timeout_ms, matches)
}

/// Writes a report and returns the next input report, whatever it is
/// (HeadsetControl's write-then-read pattern).
pub fn write_read(
    dev: &HidDevice,
    request: &[u8],
    buf_len: usize,
    timeout_ms: u64,
) -> Option<Vec<u8>> {
    exchange(dev, request, buf_len, timeout_ms, |_| true)
}

/// Empties any reports that are already queued, so a reply is not confused
/// with an old notification.
pub fn drain(dev: &HidDevice) {
    let mut buf = [0u8; 256];
    for _ in 0..16 {
        match dev.read_timeout(&mut buf, 0) {
            Ok(n) if n > 0 => continue,
            _ => break,
        }
    }
}

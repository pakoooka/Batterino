//! Lemokey G2 USB and 2.4 GHz battery reporting. See THIRD_PARTY.md for the protocol evidence.

use hidapi::HidApi;
use std::time::{Duration, Instant};

fn g2_transport(vendor: u16, product: u16, interface: i32, page: u16, usage: u16) -> Option<usize> {
    if (vendor, interface, page, usage) != (0x362d, 4, 0xffc1, 1) { return None; }
    match product {
        0xd035 => Some(0), // Direct USB, including while charging.
        0xd028 => Some(1), // Ultra-Link 2.4 GHz receiver.
        _ => None,
    }
}

fn transport(info: &hidapi::DeviceInfo) -> Option<usize> {
    g2_transport(info.vendor_id(), info.product_id(), info.interface_number(), info.usage_page(), info.usage())
}

pub fn g2_present(api: &HidApi) -> bool {
    api.device_list().any(|info| transport(info).is_some())
}

pub fn g2_battery(api: &HidApi) -> Option<(u8, &'static str)> {
    // Both endpoints can be enumerated even while only one answers.
    for priority in 0..=1 {
        for info in api.device_list().filter(|info| transport(info) == Some(priority)) {
            if let Some(reading) = read_battery(api, info) { return Some(reading); }
        }
    }
    None
}

fn read_battery(api: &HidApi, receiver: &hidapi::DeviceInfo) -> Option<(u8, &'static str)> {
    let device = receiver.open_device(api).ok()?;
    let mut request = [0; 64];
    request[..2].copy_from_slice(&[0xb3, 0x06]);
    if device.write(&request).ok()? != request.len() {
        return None;
    }

    let deadline = Instant::now() + Duration::from_millis(500);
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let mut report = [0; 64];
        let count = device.read_timeout(&mut report, remaining.as_millis().max(1) as i32).ok()?;
        if count == 0 {
            return None;
        }
        let Some([0xb4, 0x06, .., battery]) = report[..count].get(..21) else {
            continue;
        };
        let level = battery & 0x7f;
        if level <= 100 {
            let status = if battery & 0x80 != 0 { "Charging" } else { "On battery" };
            return Some((level, status));
        }
    }
    None
}

#[test]
#[ignore = "requires a connected Lemokey G2 USB cable or 2.4 GHz receiver"]
fn connected_g2_reads_battery() {
    let api = HidApi::new().unwrap();
    let (level, status) = g2_battery(&api).expect("G2 returned no battery report");
    println!("Lemokey G2: {level}% ({status})");
}

#[test]
fn the_wired_battery_collection_takes_priority_over_the_receiver() {
    assert_eq!(g2_transport(0x362d, 0xd035, 4, 0xffc1, 1), Some(0));
    assert_eq!(g2_transport(0x362d, 0xd028, 4, 0xffc1, 1), Some(1));
    assert_eq!(g2_transport(0x362d, 0xd035, 0, 1, 2), None);
    assert_eq!(g2_transport(0x3434, 0xd035, 4, 0xffc1, 1), None);
}
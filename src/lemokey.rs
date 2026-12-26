//! Lemokey G2 2.4 GHz battery reporting. See THIRD_PARTY.md for the protocol evidence.

use hidapi::HidApi;
use std::time::{Duration, Instant};

pub fn g2_battery(api: &HidApi) -> Option<(u8, &'static str)> {
    let receiver = api.device_list().find(|info| {
        (info.vendor_id(), info.product_id(), info.interface_number()) == (0x362d, 0xd028, 4)
            && (info.usage_page(), info.usage()) == (0xffc1, 1)
    })?;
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
#[ignore = "requires a connected Lemokey G2 2.4 GHz receiver"]
fn connected_g2_reads_battery() {
    let api = HidApi::new().unwrap();
    let (level, status) = g2_battery(&api).expect("G2 returned no battery report");
    println!("Lemokey G2: {level}% ({status})");
}

//! Model-specific IDs only. Shared receivers and generic Mac-mode IDs
//! need the reported product name or HID type to identify a keyboard.
pub fn lookup(vid: u16, pid: u16) -> Option<&'static str> {
    Some(match (vid, pid) {
        // https://github.com/calamity-inc/Soup/blob/senpai/soup/AnalogueKeyboard.cpp
        (0x3434, 0x0b10..=0x0b12) => "Keychron Q1 HE",
        (0x3434, 0x0b30) => "Keychron Q3 HE",
        (0x3434, 0x0b50) => "Keychron Q5 HE",
        (0x3434, 0x0e20..=0x0e22) => "Keychron K2 HE",
        (0x362d, 0x0610 | 0x0611) => "Lemokey P1 HE",
        (0x352d, 0x2382) => "DrunkDeer G65",
        (0x352d, 0x2384) => "DrunkDeer G60",
        (0x352d, 0x2386 | 0x2391) => "DrunkDeer G75",
        (0x373b, 0x1053..=0x1056 | 0x105d) => "Madlions MAD60HE",
        (0x373b, 0x1058..=0x105a | 0x105c | 0x1125) => "Madlions MAD68HE",
        (0x373b, 0x10a7) => "Madlions MAD68R",
        // https://github.com/openrazer/openrazer/blob/master/driver/razerkbd_driver.h
        (0x1532, 0x0258 | 0x0271) => "Razer BlackWidow V3 Mini HyperSpeed",
        (0x1532, 0x025a | 0x025c) => "Razer BlackWidow V3 Pro",
        (0x1532, 0x028d) => "Razer BlackWidow V4 Pro",
        (0x1532, 0x0290 | 0x0292) => "Razer DeathStalker V2 Pro",
        (0x1532, 0x0295) => "Razer DeathStalker V2",
        (0x1532, 0x0296 | 0x0298) => "Razer DeathStalker V2 Pro TKL",
        (0x1532, 0x02a6) => "Razer Huntsman V3 Pro",
        (0x1532, 0x02a7) => "Razer Huntsman V3 Pro TKL",
        (0x1532, 0x02b0) => "Razer Huntsman V3 Pro Mini",
        (0x1532, 0x02b9 | 0x02ba) => "Razer BlackWidow V4 Mini HyperSpeed",
        (0x1532, 0x02cf) => "Razer Huntsman V3 Pro 8KHz",
        (0x1532, 0x02d2 | 0x02d4) => "Razer BlackWidow V4 Low Profile TKL HyperSpeed",
        (0x1532, 0x02ea) => "Razer Huntsman V3 HE Magnetic TKL 8KHz",
        // https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/descriptors.py
        (0x046d, 0xb350) => "Logitech Craft",
        (0x046d, 0xb35b) => "Logitech MX Keys",
        (0x046d, 0xc343) => "Logitech G915 TKL",
        (0x046d, 0xc336) => "Logitech G213",
        (0x046d, 0xc33c) => "Logitech G512",
        (0x046d, 0xc33f) => "Logitech G815",
        (0x046d, 0xc341) => "Logitech K845",
        _ => return None,
    })
}

#[test]
fn keyboard_ids_respect_vendor_layout_and_shared_receivers() {
    assert_eq!(lookup(0x3434, 0x0e22), Some("Keychron K2 HE"));
    assert_eq!(lookup(0x362d, 0x0611), Some("Lemokey P1 HE"));
    assert_eq!(lookup(0x1532, 0x025c), Some("Razer BlackWidow V3 Pro"));
    assert_eq!(lookup(0x046d, 0xc343), Some("Logitech G915 TKL"));
    for pair in [(0x3434, 0x0611), (0x046d, 0xc52b), (0x05ac, 0x024f), (0x362d, 0xd028)] {
        assert_eq!(lookup(pair.0, pair.1), None);
    }
}

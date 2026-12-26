//! Device identities only. A matching receiver does not establish a battery level.
//! Sources: https://github.com/emirmrkaljevic/usb-rea/blob/main/docs/known-devices.md
//! https://github.com/ferloom/Wireless-Device-Battery-Monitor/issues/277
//! https://github.com/openrazer/openrazer/blob/master/driver/razeraccessory_driver.h

pub fn lookup(vid: u16, pid: u16) -> Option<&'static str> {
    Some(match (vid, pid) {
        (0x03f0, 0x098d) => "HyperX Cloud Alpha Wireless",
        (0x03f0, 0x05b7 | 0x0c9d) => "HyperX Cloud III Wireless",
        (0x0951, 0x16c4) => "HyperX Cloud Flight",
        (0x046d, 0x0a1f) => "Logitech G930",
        (0x046d, 0x0a5b) => "Logitech G933",
        (0x046d, 0x0a5c) => "Logitech G633",
        (0x046d, 0x0a87) => "Logitech G935",
        (0x046d, 0x0a89) => "Logitech G635",
        (0x046d, 0x0ab5 | 0x0afe | 0x0b1f) => "Logitech G733",
        (0x046d, 0x0ac4) => "Logitech G535",
        (0x054c, 0x0ebf) => "Sony INZONE H5",
        (0x0ecb, 0x2069) => "JBL Quantum 810",
        (0x0ecb, 0x2088 | 0x209c) => "JBL Quantum 910",
        (0x1038, 0x1252) => "SteelSeries Arctis Pro",
        (0x1038, 0x1260 | 0x12ad) => "SteelSeries Arctis 7",
        (0x1038, 0x1280) => "SteelSeries Arctis Pro GameDAC",
        (0x1038, 0x12b3 | 0x12b6) => "SteelSeries Arctis 1 Wireless",
        (0x1038, 0x12c2) => "SteelSeries Arctis 9",
        (0x1038, 0x12d5) => "SteelSeries Arctis 7P",
        (0x1038, 0x12d7) => "SteelSeries Arctis 7X",
        (0x1038, 0x12e0) => "SteelSeries Arctis Nova Pro Wireless",
        (0x1038, 0x12e5 | 0x225d) => "SteelSeries Arctis Nova Pro Wireless X",
        (0x1038, 0x2202) => "SteelSeries Arctis Nova 7",
        (0x1038, 0x220e | 0x2212 | 0x2216 | 0x2236) => "SteelSeries Arctis 7+",
        (0x1038, 0x227e) => "SteelSeries Arctis Nova 7 Gen 2",
        (0x1038, 0x22ad) => "SteelSeries Arctis Nova 7X Gen 2",
        (0x1395, 0x009a) => "Sennheiser GSP 370",
        (0x1532, 0x0f19) => "Razer Kraken Kitty Edition",
        (0x1b1c, 0x1b27) => "Corsair Void Wireless",
        (0x1e7d, 0x3a37) => "ROCCAT Elo 7.1 Air",
        _ => return None,
    })
}

#[test]
fn headset_ids_are_vendor_specific() {
    assert_eq!(lookup(0x046d, 0x0ab5), Some("Logitech G733"));
    assert_eq!(lookup(0x046d, 0x0afe), lookup(0x046d, 0x0ab5));
    assert_eq!(lookup(0x1038, 0x2202), Some("SteelSeries Arctis Nova 7"));
    assert_eq!(lookup(0x0ecb, 0x2088), Some("JBL Quantum 910"));
    assert_eq!(lookup(0x1532, 0x0ab5), None);
    assert_eq!(lookup(0x046d, 0xffff), None);
}

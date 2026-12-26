// Model-specific IDs only. Shared receivers cannot identify the paired peripheral.
// https://github.com/openrazer/openrazer/blob/master/driver/razermouse_driver.h
// https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/descriptors.py
// https://usb-ids.gowdy.us/read/UD/046d
pub fn lookup(vid: u16, pid: u16) -> Option<&'static str> {
    Some(match (vid, pid) {
        (0x046d, 0xc06b) => "Logitech G700",
        (0x046d, 0xc07c) => "Logitech G700s",
        (0x046d, 0xc07d) => "Logitech G502",
        (0x046d, 0xc07e) => "Logitech G402",
        (0x046d, 0xc081) => "Logitech G900",
        (0x046d, 0xc082) => "Logitech G403",
        (0x046d, 0xc083) => "Logitech G403 Prodigy",
        (0x046d, 0xc086) => "Logitech G903 Lightspeed",
        (0x046d, 0xc087) => "Logitech G703 Lightspeed",
        (0x046d, 0xc088) => "Logitech G Pro Wireless",
        (0x046d, 0xc08b) => "Logitech G502 Hero",
        (0x046d, 0xc08d) => "Logitech G502 Lightspeed",
        (0x046d, 0xc090) => "Logitech G703 Hero",
        (0x046d, 0xc091) => "Logitech G903 Hero",
        (0x046d, 0xc094) => "Logitech Pro X Wireless",
        (0x046d, 0xb012) => "Logitech MX Master",
        (0x046d, 0xb019) => "Logitech MX Master 2S",
        (0x046d, 0xb020 | 0xc08a) => "Logitech MX Vertical",
        (0x046d, 0xb023) => "Logitech MX Master 3",
        (0x1b1c, 0x1b5e | 0x1b65) => "Corsair Harpoon Wireless",
        (0x1532, 0x0013) => "Razer Orochi 2011",
        (0x1532, 0x001f) => "Razer Naga Epic",
        (0x1532, 0x0024 | 0x0025) => "Razer Mamba 2012",
        (0x1532, 0x0032) => "Razer Ouroboros",
        (0x1532, 0x0039) => "Razer Orochi 2013",
        (0x1532, 0x003e) => "Razer Naga Epic Chroma",
        (0x1532, 0x0044 | 0x0045) => "Razer Mamba",
        (0x1532, 0x0048) => "Razer Orochi Chroma",
        (0x1532, 0x0059 | 0x005a) => "Razer Lancehead",
        (0x1532, 0x0062) => "Razer Atheris",
        (0x1532, 0x006f | 0x0070) => "Razer Lancehead Wireless",
        (0x1532, 0x0072 | 0x0073) => "Razer Mamba Wireless",
        (0x1532, 0x0077 | 0x0080) => "Razer Pro Click",
        (0x1532, 0x007a | 0x007b) => "Razer Viper Ultimate",
        (0x1532, 0x007c | 0x007d) => "Razer DeathAdder V2 Pro",
        (0x1532, 0x0083) => "Razer Basilisk X HyperSpeed",
        (0x1532, 0x0086 | 0x0088) => "Razer Basilisk Ultimate",
        (0x1532, 0x008f | 0x0090) => "Razer Naga Pro",
        (0x1532, 0x0094 | 0x0095) => "Razer Orochi V2",
        (0x1532, 0x009a) => "Razer Pro Click Mini",
        (0x1532, 0x009c) => "Razer DeathAdder V2 X HyperSpeed",
        (0x1532, 0x009e | 0x009f) => "Razer Viper Mini SE",
        (0x1532, 0x00a5 | 0x00a6) => "Razer Viper V2 Pro",
        (0x1532, 0x00a7 | 0x00a8) => "Razer Naga V2 Pro",
        (0x1532, 0x00aa | 0x00ab) => "Razer Basilisk V3 Pro",
        (0x1532, 0x00af | 0x00b0) => "Razer Cobra Pro",
        (0x1532, 0x00b4) => "Razer Naga V2 HyperSpeed",
        (0x1532, 0x00b6 | 0x00b7 | 0x00c2 | 0x00c3) => "Razer DeathAdder V3 Pro",
        (0x1532, 0x00b8) => "Razer Viper V3 HyperSpeed",
        (0x1532, 0x00b9) => "Razer Basilisk V3 X HyperSpeed",
        (0x1532, 0x00be | 0x00bf) => "Razer DeathAdder V4 Pro",
        (0x1532, 0x00c0 | 0x00c1) => "Razer Viper V3 Pro",
        (0x1532, 0x00c4 | 0x00c5) => "Razer DeathAdder V3 HyperSpeed",
        (0x1532, 0x00c7 | 0x00c8) => "Razer Pro Click V2 Vertical Edition",
        (0x1532, 0x00cc | 0x00cd) => "Razer Basilisk V3 Pro 35K",
        (0x1532, 0x00d0 | 0x00d1) => "Razer Pro Click V2",
        (0x1532, 0x00d3 | 0x00d4) => "Razer Basilisk Mobile",
        (0x1532, 0x00d6 | 0x00d7) => "Razer Basilisk V3 Pro 35K Phantom Green",
        (0x1532, 0x00da | 0x00db) => "Razer Cobra HyperSpeed",
        (0x1532, 0x00de | 0x00df) => "Razer Viper V3 Pro SE",
        (0x1532, 0x00e0) => "Razer Orochi V2 2026",
        (0x1532, 0x00e5 | 0x00e6) => "Razer Viper V4 Pro",
        _ => return None,
    })
}

#[test]
fn identifies_mice_without_claiming_shared_receivers() {
    assert_eq!(lookup(0x046d, 0xc08d), Some("Logitech G502 Lightspeed"));
    assert_eq!(lookup(0x1532, 0x00c1), Some("Razer Viper V3 Pro"));
    assert_eq!(lookup(0x1b1c, 0x1b65), Some("Corsair Harpoon Wireless"));
    assert_eq!(lookup(0x046d, 0xc52b), None);
    assert_eq!(lookup(0x1532, 0x00b3), None);
    assert_eq!(lookup(0x046d, 0x00c1), None);
}

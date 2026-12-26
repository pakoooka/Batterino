use super::{audio_ids, keyboard_ids, mouse_ids};

pub fn model(vid: u16, pid: u16) -> Option<(&'static str, &'static str)> {
    mouse_ids::lookup(vid, pid)
        .map(|name| (name, "mouse"))
        .or_else(|| keyboard_ids::lookup(vid, pid).map(|name| (name, "keyboard")))
        .or_else(|| audio_ids::lookup(vid, pid).map(|name| (name, "headphones")))
        .or_else(|| match (vid, pid) {
            (0x054c, 0x05c4 | 0x09cc) => Some(("DualShock 4", "controller")),
            (0x054c, 0x0ce6) => Some(("DualSense", "controller")),
            (0x054c, 0x0df2) => Some(("DualSense Edge", "controller")),
            (0x057e, 0x2009) => Some(("Switch Pro Controller", "controller")),
            (0x057e, 0x2006 | 0x2007) => Some(("Joy-Con", "controller")),
            _ => None,
        })
}

pub fn usage(page: u16, code: u16) -> Option<&'static str> {
    match (page, code) {
        (1, 2) => Some("mouse"),
        (1, 6 | 7) => Some("keyboard"),
        (1, 4 | 5 | 8) | (5, 1..=3) => Some("controller"),

        (13, 5) => Some("touchpad"),
        _ => None,
    }
}

pub fn by_name(name: &str) -> Option<&'static str> {
    let n: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let has = |terms: &[&str]| terms.iter().any(|term| n.contains(term));
    let kind = if has(&[
        "earbud",
        "airpods",
        "galaxybuds",
        "freebuds",
        "pixelbuds",
        "earphone",
        "wf1000",
        "inzonebuds",
    ]) {
        "earbuds"
    } else if has(&[
        "headset",
        "headphone",
        "arctis",
        "quantum",
        "wh1000",
        "whch",
        "blackshark",
        "kraken",
        "barracuda",
        "hyperxcloud",
        "cloudalpha",
        "cloudflight",
        "logitechg733",
        "logitechg935",
        "logitechgprohead",
        "corsairvoid",
        "corsairhs",
        "virtuoso",
        "turtlebeachstealth",
        "audezemaxwell",
        "astroa50",
        "inzoneh",
        "soundcorelifeq",
        "boseqc",
        "quietcomfort",
        "sennheisermomentum",
    ]) {
        "headphones"
    } else if has(&[
        "gamepad",
        "controller",
        "dualsense",
        "dualshock",
        "8bitdo",
        "joycon",
        "gamesir",
        "flydigi",
        "gulikit",
        "vader4",
        "xboxwireless",
    ]) {
        "controller"
    } else if has(&[
        "microphone",
        "wirelessmic",
        "yeti",
        "quadcast",
        "seiren",
        "solocast",
    ]) {
        "microphone"
    } else if has(&[
        "speaker",
        "jblflip",
        "jblcharge",
        "jblgo",
        "jblclip",
        "jblxtreme",
        "wonderboom",
        "megaboom",
    ]) {
        "speaker"
    } else if has(&["touchpad", "trackpad"]) {
        "touchpad"
    } else if has(&[
        "keyboard",
        "keypad",
        "numpad",
        "mxkeys",
        "blackwidow",
        "huntsman",
        "deathstalker",
        "apexpro",
        "apex7",
        "wooting",
        "drunkdeer",
        "madlions",
        "aulaf75",
        "aulaf87",
        "aulaf99",
        "aulaf108",
        "aulawin",
        "royalkludge",
        "rk61",
        "rk68",
        "rkm75",
        "epomakerth",
        "th80",
        "akko5075",
        "akko3068",
        "monsgeek",
        "nuphy",
        "duckyone",
        "annepro",
        "g915",
        "g815",
        "g715",
        "g613",
        "g515",
        "logitechk",
        "logitechmxmechanical",
        "logitechpopkeys",
        "corsairk",
        "redragonk",
        "lemokeyp",
        "lemokeyl",
        "lemokeyx",
        "attacksharkk",
        "attacksharkx68",
        "attacksharkx65",
        "attacksharkx60",
        "ajazzak",
        "yunzii",
        "ez63",
        "rainy75",
        "bridge75",
        "womier",
        "vgnv87",
    ]) || n.strip_prefix("keychron").is_some_and(|s| {
        s.starts_with(['k', 'q', 'v', 'b', 'c', 's'])
            && s.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
    }) {
        "keyboard"
    } else if has(&[
        "mouse",
        "trackball",
        "superlight",
        "mxmaster",
        "mxanywhere",
        "mxvertical",
        "mxergo",
        "g502",
        "g305",
        "g304",
        "g703",
        "g903",
        "g309",
        "gprowireless",
        "deathadder",
        "basilisk",
        "viper",
        "orochi",
        "naga",
        "cobrapro",
        "aerox",
        "rival3",
        "primewireless",
        "keychronm",
        "lemokeyg",
        "attacksharkx",
        "attacksharkr",
        "attacksharkm",
        "aulasc",
        "vgnf",
        "vgndragonfly",
        "vxe",
        "atkf1",
        "atkx1",
        "lamzu",
        "pulsarx",
        "endgamegear",
        "xm2",
        "op18k",
        "ninjutso",
        "sorav2",
        "wlmouse",
        "beastx",
        "finalmouse",
        "ultralightx",
        "gloriousmodel",
        "zaopin",
        "deluxm",
        "ajazzaj",
        "darmoshark",
        "zowieec",
        "roccatkone",
        "corsairdark",
        "harpoon",
        "ironclaw",
        "sabrepro",
        "hyperxpulsefire",
    ]) {
        "mouse"
    } else {
        return None;
    };
    Some(kind)
}

// Windows may expose USB, HID or Bluetooth hardware IDs on the battery node.
pub fn windows_id(ids: &str) -> Option<&'static str> {
    for id in ids.split('\0') {
        let id = id.to_ascii_uppercase();
        let Some(vendor) = id.split_once("VID_").map(|(_, s)| s) else {
            continue;
        };
        let Some(product) = vendor.split_once("PID_").map(|(_, s)| s) else {
            continue;
        };
        let hex = |s: &str| u16::from_str_radix(s.get(..4)?, 16).ok();
        if let Some((_, kind)) = hex(vendor).zip(hex(product)).and_then(|(v, p)| model(v, p)) {
            return Some(kind);
        }
    }
    None
}

#[test]
fn offline_lookup() {
    for (name, kind) in [
        ("AULA F75", "keyboard"),
        ("Attack Shark X3", "mouse"),
        ("Attack Shark X68 HE", "keyboard"),
        ("Keychron K2 Pro", "keyboard"),
        ("Keychron M3", "mouse"),
        ("Razer BlackShark V2", "headphones"),
        ("SteelSeries Arctis Nova", "headphones"),
        ("8BitDo Ultimate", "controller"),
        ("Galaxy Buds2", "earbuds"),
        ("MX Master 3S", "mouse"),
    ] {
        assert_eq!(by_name(name), Some(kind), "{name}");
    }
    assert_eq!(by_name("USB Receiver"), None);
    assert_eq!(windows_id("HID\\VID_046D&PID_C07D"), Some("mouse"));
    assert_eq!(usage(1, 6), Some("keyboard"));
}

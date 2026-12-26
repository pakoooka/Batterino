use std::{env, fs, path::PathBuf};

#[derive(Clone, Copy)]
pub struct Settings {
    pub theme: usize,
    pub accent: usize,
    pub theme_rgb: Option<u32>,
    pub accent_rgb: Option<u32>,
    pub last_theme: Option<u32>,
    pub last_accent: Option<u32>,
    pub layout: usize,
    pub style: usize,
    pub menu: bool,
    pub hide: bool,
    pub compact: bool,
    pub gpu: bool,
    pub tray: bool,
    pub favorite: usize,
    pub pinned: bool,
    pub close_to_tray: bool,
    pub startup: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: 0, accent: 0, theme_rgb: None, accent_rgb: None,
            last_theme: None, last_accent: None, layout: 0, style: 0,
            menu: false, hide: false, compact: false, gpu: false,
            tray: true, favorite: usize::MAX, pinned: false,
            close_to_tray: true, startup: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    let root = env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty())?;
    Some(PathBuf::from(root).join("Batterino").join("settings.ini"))
}

pub fn exists() -> bool { path().is_some_and(|p| p.is_file()) }

pub fn hidden_devices() -> Vec<String> {
    path().and_then(|p| fs::read_to_string(p.with_file_name("hidden.txt")).ok())
        .unwrap_or_default().lines().map(String::from).collect()
}

pub fn save_hidden(names: &[String]) -> std::io::Result<()> {
    let p = path().ok_or(std::io::ErrorKind::NotFound)?.with_file_name("hidden.txt");
    fs::create_dir_all(p.parent().unwrap())?;
    fs::write(p, names.join("\n"))
}

#[cfg(feature = "installer")]
pub fn remove_saved() -> std::io::Result<()> {
    let Some(p) = path() else { return Ok(()); };
    remove_saved_from(p.parent().unwrap())
}

#[cfg(feature = "installer")]
fn remove_saved_from(dir: &std::path::Path) -> std::io::Result<()> {
    for name in ["settings.ini", "hidden.txt", "device-order.txt", "window.ini"] {
        if let Err(e) = fs::remove_file(dir.join(name)) {
            if e.kind() != std::io::ErrorKind::NotFound { return Err(e); }
        }
    }
    let _ = fs::remove_dir(dir);
    Ok(())
}

#[cfg(all(test, feature = "installer"))]
#[test]
fn removing_preferences_includes_saved_window_position() {
    let dir = crate::new_staging_dir(&env::temp_dir(), "batterino-settings-test").unwrap();
    for name in ["settings.ini", "hidden.txt", "device-order.txt", "window.ini"] {
        fs::write(dir.join(name), "test").unwrap();
    }
    remove_saved_from(&dir).unwrap();
    assert!(!dir.exists());
}

pub fn needs_background_defaults() -> bool {
    path().and_then(|p| fs::read_to_string(p).ok())
        .is_some_and(|data| !data.lines().any(|line| line.trim() == "background_defaults=1"))
}

pub fn needs_palette_defaults() -> bool {
    path().and_then(|p| fs::read_to_string(p).ok())
        .is_some_and(|data| !data.lines().any(|line| line.trim() == "palette_defaults=1"))
}

pub fn load() -> Settings {
    let Some(data) = path().and_then(|p| fs::read_to_string(p).ok()) else {
        return Settings::default();
    };
    parse(&data)
}

fn parse(data: &str) -> Settings {
    let mut s = Settings::default();
    for line in data.lines() {
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let color = match key.trim() {
            "theme_rgb" => Some(&mut s.theme_rgb),
            "accent_rgb" => Some(&mut s.accent_rgb),
            "last_theme" => Some(&mut s.last_theme),
            "last_accent" => Some(&mut s.last_accent),
            _ => None,
        };
        if let Some(slot) = color {
            let hex = raw.trim().trim_start_matches('#');
            *slot = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
            continue;
        }
        let Ok(value) = raw.trim().parse::<usize>() else {
            continue;
        };
        match key.trim() {
            "theme" => s.theme = value.min(5),
            "accent" => s.accent = value.min(5),
            "layout" => s.layout = value.min(2),
            "style" => s.style = value.min(2),
            "menu" => s.menu = value == 1,
            "hide" => s.hide = value == 1,
            "compact" => s.compact = value == 1,
            "gpu" => s.gpu = value == 1,
            "tray" => s.tray = value == 1,
            "favorite" => s.favorite = value,
            "pinned" => s.pinned = value == 1,
            "close_to_tray" => s.close_to_tray = value == 1,
            "startup" => s.startup = value == 1,
            _ => {}
        }
    }
    if !data.lines().any(|line| line.trim() == "background_defaults=1") {
        s.tray = true;
        s.close_to_tray = true;
    }
    if !data.lines().any(|line| line.trim() == "palette_defaults=1") {
        s.theme = Settings::default().theme;
        s.accent = Settings::default().accent;
        s.theme_rgb = None;
        s.accent_rgb = None;
        s.last_theme = None;
        s.last_accent = None;
    }
    s.last_theme = s.last_theme.or(s.theme_rgb);
    s.last_accent = s.last_accent.or(s.accent_rgb);
    s
}

pub fn save(s: Settings) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        if fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    let mut data = format!(
        "theme={}\naccent={}\nlayout={}\nstyle={}\nmenu={}\nhide={}\ncompact={}\ntray={}\nfavorite={}\npinned={}\n",
        s.theme.min(5),
        s.accent.min(5),
        s.layout.min(2),
        s.style.min(2),
        s.menu as u8,
        s.hide as u8,
        s.compact as u8,
        s.tray as u8,
        s.favorite,
        s.pinned as u8
    );
    data.push_str(&format!("background_defaults=1\npalette_defaults=1\nclose_to_tray={}\nstartup={}\n", s.close_to_tray as u8, s.startup as u8));
    data.push_str(&format!("gpu={}\n", s.gpu as u8));
    for (key, value) in [
        ("theme_rgb", s.theme_rgb),
        ("accent_rgb", s.accent_rgb),
        ("last_theme", s.last_theme.or(s.theme_rgb)),
        ("last_accent", s.last_accent.or(s.accent_rgb)),
    ] {
        if let Some(rgb) = value {
            data.push_str(&format!("{key}=#{:06X}\n", rgb & 0xFFFFFF));
        }
    }
    let _ = fs::write(p, data);
}

pub const THEMES: [&str; 6] = ["Dark", "OLED", "Green", "Purple", "Red", "Light"];

pub fn palette(theme: usize, accent: usize) -> [u32; 9] {
    const ACCENTS: [u32; 6] = [0x00E84A, 0x2995FF, 0x9153FF, 0xFF8700, 0xFF2BA8, 0xFF0000];
    // Author colors as RGB, then swap to Windows COLORREF.
    let mut colors: [u32; 9] = match theme.min(5) {
        0 => [
            0x181818, 0x242424, 0x303030, 0x434343, 0xFAFAFA, 0xBDBDBD, 0x00E84A, 0x000000,
            0x404040,
        ],
        1 => [
            0x000000, 0x0C0C0C, 0x191919, 0x353535, 0xFAFAFA, 0xB9B9B9, 0x52E3B2, 0x000000,
            0x333333,
        ],
        2 => [
            0x003923, 0x005236, 0x076744, 0x16865A, 0xF5FFF9, 0xBFF7D9, 0xAAE68A, 0x081B13,
            0x167951,
        ],
        3 => [
            0x171326, 0x221D36, 0x30294A, 0x43395E, 0xF7F1FF, 0xBEB1D7, 0xC4A0FF, 0x170F28,
            0x423958,
        ],
        4 => [
            0x5C0507, 0x890B0F, 0xA81519, 0xD53235, 0xFFF8FA, 0xFFDEDA, 0xFF2519, 0x0B0000,
            0xC03236,
        ],
        _ => [
            0xF1F4F9, 0xFFFFFF, 0xE7ECF5, 0xCFD8E6, 0x17223A, 0x52617A, 0x006D59, 0xFFFFFF,
            0x8492A7,
        ],
    };
    colors[6] = ACCENTS[accent.min(5)];
    colors[7] = ink(colors[6]);
    colors.map(|rgb| rgb.swap_bytes() >> 8)
}

fn luminance(rgb: u32) -> f64 {
    let channel = |shift: u32| {
        let c = ((rgb >> shift) & 255) as f64 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn ink(rgb: u32) -> u32 {
    if luminance(rgb) > 0.179 {
        0
    } else {
        0xFFFFFF
    }
}

pub fn swatch(rgb: u32) -> (u32, u32) {
    (rgb.swap_bytes() >> 8, ink(rgb))
}

pub fn light(s: Settings) -> bool {
    s.theme_rgb.map_or(s.theme.min(5) == 5, |rgb| ink(rgb) == 0)
}

fn mix(a: u32, b: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let x = (a >> shift) & 255;
        let y = (b >> shift) & 255;
        ((x * (100 - percent) + y * percent + 50) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

pub fn active(s: Settings) -> [u32; 9] {
    let base = if s.theme_rgb.is_some() {
        if light(s) {
            5
        } else {
            0
        }
    } else {
        s.theme
    };
    let mut colors = palette(base, s.accent);
    if let Some(bg) = s.theme_rgb {
        let l = luminance(bg);
        let text = ink(bg);
        // Mid-tone backgrounds need surfaces that move away from the text color.
        let (target, step) = if l < 0.06 || l > 0.70 {
            (text, 5)
        } else {
            (text ^ 0xFFFFFF, 10)
        };
        let mut muted = mix(bg, text, 75);
        let card = mix(bg, target, step);
        let raised = mix(bg, target, step * 2);
        for surface in [bg, card, raised] {
            let a = luminance(surface) + 0.05;
            let b = luminance(muted) + 0.05;
            if a.max(b) / a.min(b) < 4.5 {
                muted = text;
            }
        }
        let custom = [bg, card, raised, mix(bg, text, 23), text, muted];
        colors[..6].copy_from_slice(&custom.map(|rgb| rgb.swap_bytes() >> 8));
        let track = if text == 0 {
            let max_luminance = (luminance(card) + 0.05) / 3.0 - 0.05;
            (40..=100).step_by(5)
                .map(|amount| mix(card, text, amount))
                .find(|&shade| luminance(shade) <= max_luminance)
                .unwrap_or(text)
        } else {
            mix(card, text, 18)
        };
        colors[8] = track.swap_bytes() >> 8;
    }
    if let Some(rgb) = s.accent_rgb {
        colors[6] = rgb.swap_bytes() >> 8;
        colors[7] = ink(rgb);
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_defaults_and_saved_choices() {
        let defaults = Settings::default();
        assert!(defaults.tray && defaults.close_to_tray && !defaults.startup);
        let legacy = parse("tray=0\nclose_to_tray=0\nstartup=0\n");
        assert!(legacy.tray && legacy.close_to_tray && !legacy.startup);
        let saved = parse("background_defaults=1\ntray=0\nclose_to_tray=0\nstartup=0\n");
        assert!(!saved.tray && !saved.close_to_tray && !saved.startup);
    }

    #[test]
    fn dark_and_green_are_the_default_palette() {
        let defaults = Settings::default();
        assert_eq!((defaults.theme, defaults.accent), (0, 0));
        let migrated = parse("theme=3\naccent=2\n");
        assert_eq!((migrated.theme, migrated.accent), (0, 0));
        let saved = parse("palette_defaults=1\ntheme=3\naccent=2\n");
        assert_eq!((saved.theme, saved.accent), (3, 2));
    }

    #[test]
    fn accent_shades_match_across_themes() {
        let expected = [0x00E84A_u32, 0x2995FF, 0x9153FF, 0xFF8700, 0xFF2BA8, 0xFF0000];
        for (accent, rgb) in expected.into_iter().enumerate() {
            for theme in 0..THEMES.len() {
                let colors = active(Settings { theme, accent, ..Settings::default() });
                assert_eq!(colors[6].swap_bytes() >> 8, rgb);
            }
        }
    }

    #[test]
    fn light_meter_tracks_contrast_with_cards() {
        for theme_rgb in [None, Some(0xFFFFFF), Some(0xF1F4F9), Some(0x808080), Some(0x00CC66)] {
            let s = Settings { theme: 5, theme_rgb, ..Settings::default() };
            assert!(light(s));
            let colors = active(s);
            let card = luminance(colors[1].swap_bytes() >> 8) + 0.05;
            let track = luminance(colors[8].swap_bytes() >> 8) + 0.05;
            assert!(card / track >= 3.0, "Insufficient track contrast for {theme_rgb:?}");
        }
    }

    #[test]
    fn dark_surfaces_and_text_are_neutral() {
        let p = palette(0, 0);
        for i in [0, 1, 2, 3, 4, 5, 8] {
            assert_eq!(p[i], (p[i] & 255) * 0x010101);
        }
    }

    #[test]
    fn accent_is_independent_of_dark_green_and_red_themes() {
        for theme in [0, 2, 4] {
            for accent in 0..6 {
                let p = active(Settings {
                    theme,
                    accent,
                    ..Settings::default()
                });
                assert_eq!(&p[6..8], &palette(0, accent)[6..8]);
                assert_eq!(&p[..6], &palette(theme, 0)[..6]);
                assert_eq!(p[8], palette(theme, 0)[8]);
            }
        }
    }

    #[test]
    fn colored_themes_have_readable_text() {
        for theme in [2, 4] {
            let l = palette(theme, 0).map(|c| luminance(c.swap_bytes() >> 8) + 0.05);
            for surface in &l[..3] {
                for text in &l[4..6] {
                    assert!(text / surface >= 4.5);
                }
            }
        }
    }

    #[test]
    fn purple_accent_uses_readable_text_in_each_theme() {
        for theme in 0..6 {
            let p = palette(theme, 2);
            let rgb = p[6].swap_bytes() >> 8;
            assert_eq!(p[7], 0);
            let bg = luminance(rgb) + 0.05;
            let fg = luminance(p[7]) + 0.05;
            assert!(bg.max(fg) / bg.min(fg) >= 4.5);
        }
    }
}

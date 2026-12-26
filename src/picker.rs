use crate::{block, txt};
use std::ffi::c_void;
use windows_sys::Win32::Graphics::Gdi::*;

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
}
#[link(name = "kernel32")]
extern "system" {
    fn GlobalLock(mem: *mut c_void) -> *const u16;
    fn GlobalSize(mem: *mut c_void) -> usize;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GlobalAlloc(flags: u32, size: usize) -> *mut c_void;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
}

unsafe fn copy(text: &str) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let owner = GetActiveWindow();
    if owner.is_null() || OpenClipboard(owner) == 0 { return false; }
    let mem = GlobalAlloc(2, wide.len() * 2); // GMEM_MOVEABLE
    let mut copied = false;
    if !mem.is_null() {
        let dest = GlobalLock(mem).cast_mut();
        if !dest.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dest, wide.len());
            GlobalUnlock(mem);
            copied = EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null();
        }
        if !copied { GlobalFree(mem); }
    }
    CloseClipboard();
    copied
}

unsafe fn paste() -> Option<String> {
    if OpenClipboard(std::ptr::null_mut()) == 0 {
        return None;
    }
    let mem = GetClipboardData(13);
    let mut result = None;
    if !mem.is_null() {
        let n = (GlobalSize(mem) / 2).min(32);
        let p = GlobalLock(mem);
        if !p.is_null() {
            let buf = std::slice::from_raw_parts(p, n);
            if let Some(end) = buf.iter().position(|&x| x == 0) {
                let s = String::from_utf16_lossy(&buf[..end]);
                result = normalize_hex(&s);
            }
            GlobalUnlock(mem);
        }
    }
    CloseClipboard();
    result
}

fn normalize_hex(text: &str) -> Option<String> {
    let text = text.trim();
    let value = text.strip_prefix('#').unwrap_or(text);
    if !value.bytes().all(|c| c.is_ascii_hexdigit()) { return None; }
    match value.len() {
        3 => Some(value.chars().flat_map(|ch| [ch.to_ascii_uppercase(); 2]).collect()),
        6 => Some(value.to_ascii_uppercase()),
        _ => None,
    }
}

pub(crate) fn hsv(h: f64, s: f64, v: f64) -> u32 {
    let c = |k: f64| {
        let n = (h * 6.0 + k) % 6.0;
        (255.0 * v * (1.0 - s * (2.0 - (n - 3.0).abs()).clamp(0.0, 1.0))).round() as u32
    };
    (c(0.) << 16) | (c(4.) << 8) | c(2.)
}

pub struct Picker {
    pub theme: bool,
    pub rgb: u32,
    hue: f64,
    sat: f64,
    val: f64,
    x: i32,
    y: i32,
    drag: u8,
    hex: String,
    caret: usize,
    anchor: usize,
    mouse_selection: bool,
    focus: bool,
    held: i32,
    copied: bool,
}
const W: i32 = 240;
const H: i32 = 111;
const HEX_Y: i32 = H + 41;
const BUTTON_Y: i32 = HEX_Y + 47;
const HEX_START: i32 = 46;
const HEX_STEP: i32 = 14;

impl Picker {
    pub fn new(theme: bool, rgb: u32) -> Self {
        let mut p = Self {
            theme,
            rgb: rgb & 0xffffff,
            hue: 0.,
            sat: 0.,
            val: 0.,
            x: 0,
            y: 0,
            drag: 0,
            hex: format!("{:06X}", rgb & 0xffffff),
            caret: 6,
            anchor: 0,
            mouse_selection: false,
            focus: true,
            held: 0,
            copied: false,
        };
        p.parse();
        p
    }
    fn parse(&mut self) {
        if self.hex.len() != 6 {
            return;
        }
        self.rgb = u32::from_str_radix(&self.hex, 16).unwrap_or(self.rgb);
        let [_, r, g, b] = self.rgb.to_be_bytes().map(f64::from);
        let m = r.max(g).max(b);
        let c = m - r.min(g).min(b);
        self.val = m / 255.;
        self.sat = if m == 0. { 0. } else { c / m };
        if c > 0. {
            self.hue = if m == r {
                ((g - b) / c).rem_euclid(6.)
            } else if m == g {
                2. + (b - r) / c
            } else {
                4. + (r - g) / c
            };
            self.hue /= 6.;
        }
    }
    pub fn key(&mut self, ch: u32) -> i32 {
        match ch {
            27 => return -1,
            13 => return (self.hex.len() == 6) as i32,
            1 => {
                self.anchor = 0;
                self.caret = self.hex.len();
            }
            8 => {
                if self.caret == self.anchor {
                    self.anchor = self.caret.saturating_sub(1);
                }
                self.replace_selection("");
            }
            22 => {
                if let Some(s) = unsafe { paste() } {
                    self.hex = s;
                    self.caret = self.hex.len();
                    self.anchor = self.caret;
                }
            }
            3 => {
                let selection = self.selection();
                if !selection.is_empty() {
                    unsafe { copy(&self.hex[selection]); }
                } else {
                    self.copy_code();
                }
                return 0;
            }
            35 => self.focus = true,
            _ => {
                let Some(c) = char::from_u32(ch).filter(|c| c.is_ascii_hexdigit()) else {
                    return 0;
                };
                self.replace_selection(c.to_ascii_uppercase().encode_utf8(&mut [0; 4]));
            }
        }
        self.focus = true;
        self.mouse_selection = false;
        self.copied = false;
        self.parse();
        0
    }
    fn copy_code(&mut self) {
        if self.hex.len() == 6 {
            self.copied = unsafe { copy(&format!("#{}", self.hex)) };
        }
    }
    fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    fn replace_selection(&mut self, text: &str) {
        let selection = self.selection();
        if self.hex.len() - selection.len() + text.len() <= 6 {
            self.caret = selection.start + text.len();
            self.anchor = self.caret;
            self.hex.replace_range(selection, text);
        }
    }

    pub fn edit_key(&mut self, key: u32, shift: bool) -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT};
        let range = self.selection();
        match key as u16 {
            VK_DELETE => {
                if range.is_empty() { self.anchor = (self.caret + 1).min(self.hex.len()); }
                self.replace_selection("");
            }
            VK_HOME => self.caret = 0,
            VK_END => self.caret = self.hex.len(),
            VK_LEFT => self.caret = if shift || range.is_empty() { self.caret.saturating_sub(1) } else { range.start },
            VK_RIGHT => self.caret = if shift || range.is_empty() { (self.caret + 1).min(self.hex.len()) } else { range.end },
            _ => return false,
        }
        if !shift { self.anchor = self.caret; }
        self.mouse_selection = false;
        self.focus = true;
        self.parse();
        true
    }
    pub fn release(&mut self, x: i32, y: i32) -> i32 {
        if self.drag != 0 { self.pointer(x, y, true); }
        self.drag = 0;
        let held = std::mem::take(&mut self.held);
        let x = x - self.x;
        if held == 2 && (174..W).contains(&x) && (HEX_Y..HEX_Y + 36).contains(&(y - self.y)) {
            self.copy_code();
            return 0;
        }
        if (BUTTON_Y..BUTTON_Y + 32).contains(&(y - self.y))
            && ((held == -1 && (0..115).contains(&x)) || (held == 1 && (125..240).contains(&x)))
        {
            held
        } else {
            0
        }
    }
    pub fn cancel_pointer(&mut self) {
        self.held = 0;
        self.drag = 0;
    }
    pub fn pointer(&mut self, x: i32, y: i32, drag: bool) -> i32 {
        let (x, y) = (x - self.x, y - self.y);
        if !drag {
            self.held = 0;
            self.drag = 0;
            if !(0..W).contains(&x) {
                return 0;
            }
            if (BUTTON_Y..BUTTON_Y + 32).contains(&y) {
                if x < 115 {
                    self.held = -1;
                    return 0;
                }
                if x >= 125 {
                    self.held = self.key(13);
                    return 0;
                }
            }
            if (HEX_Y..HEX_Y + 36).contains(&y) {
                if x >= 174 {
                    self.held = 2;
                    return 0;
                }
                if x >= 169 { return 0; }
                self.focus = true;
                self.caret = self.caret_at(x);
                self.anchor = self.caret;
                self.mouse_selection = false;
                self.drag = 3;
                return 0;
            }
            self.drag = if (0..H).contains(&y) {
                1
            } else if (H + 3..H + 28).contains(&y) {
                2
            } else {
                0
            };
        }
        let f = (x as f64 / (W - 1) as f64).clamp(0., 1.);
        match self.drag {
            3 => {
                self.caret = self.caret_at(x);
                self.mouse_selection = self.caret != self.anchor;
                return 0;
            }
            1 => {
                self.sat = f;
                self.val = 1. - (y as f64 / (H - 1) as f64).clamp(0., 1.);
            }
            2 => self.hue = f,
            _ => return 0,
        }
        self.rgb = hsv(self.hue, self.sat, self.val);
        self.copied = false;
        self.hex = format!("{:06X}", self.rgb);
        self.focus = false;
        self.mouse_selection = false;
        self.caret = 6;
        self.anchor = 0;
        0
    }
    fn caret_at(&self, x: i32) -> usize {
        ((x - HEX_START + HEX_STEP / 2) / HEX_STEP).clamp(0, self.hex.len() as i32) as usize
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.x - 14..self.x + W + 14).contains(&x)
            && (self.y - 40..self.y + BUTTON_Y + 44).contains(&y)
    }
    pub fn field(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + 169).contains(&x)
            && (self.y + HEX_Y..self.y + HEX_Y + 36).contains(&y)
    }
    pub unsafe fn draw(&mut self, d: HDC, w: i32, h: i32, cx: i32, top: i32, palette: [u32; 9]) {
        let [bg, card, raised, border, fg, muted, ac, ink, _] = palette;
        self.x = (cx - W / 2).clamp(22, (w - W - 22).max(22));
        self.y = top.min(h - BUTTON_Y - 84) + 40;
        let (x, y) = (self.x, self.y);
        block(d, x - 17, y - 40, W + 34, BUTTON_Y + 84, 25, bg);
        block(d, x - 14, y - 40, W + 28, BUTTON_Y + 82, 22, border);
        block(d, x - 13, y - 39, W + 26, BUTTON_Y + 80, 21, card);
        txt(
            d,
            x,
            y - 31,
            118,
            15,
            fg,
            if self.theme {
                "Custom theme"
            } else {
                "Custom accent"
            },
            false,
        );
        txt(
            d,
            x + 120,
            y - 30,
            120,
            13,
            muted,
            "Type or pick a color",
            false,
        );
        self.gradient(d, x, y, card);
        let row = y + HEX_Y;
        block(d, x, row, 169, 36, 12, if self.focus { muted } else { border });
        block(d, x + 1, row + 1, 167, 34, 11, raised);
        txt(d, x + HEX_START - 16, row + 6, 16, 17, muted, "#", true);
        let selection = self.selection();
        let show_selection = self.focus && self.mouse_selection && !selection.is_empty();
        if show_selection {
            block(d, x + HEX_START + selection.start as i32 * HEX_STEP, row + 5,
                selection.len() as i32 * HEX_STEP, 26, 4, ac);
        }
        for (i, ch) in self.hex.char_indices() {
            let left = x + HEX_START + i as i32 * HEX_STEP;
            let color = if show_selection && selection.contains(&i) { ink } else { fg };
            txt(d, left, row + 6, HEX_STEP, 17, color,
                ch.encode_utf8(&mut [0; 4]), true);
        }
        if self.focus && self.selection().is_empty() {
            let left = x + HEX_START + self.caret as i32 * HEX_STEP;
            block(d, left, row + 6, 1, 23, 0, fg);
        }
        block(d, x + 174, row, 66, 36, 12, raised);
        txt(
            d,
            x + 174,
            row + 9,
            66,
            13,
            if self.hex.len() == 6 { fg } else { muted },
            if self.copied { "Copied" } else { "Copy HEX" },
            true,
        );
        let ready = self.hex.len() == 6;
        for (u, b, c, label) in [
            (x, raised, fg, "Cancel"),
            (
                x + 125,
                if ready { ac } else { raised },
                if ready { ink } else { muted },
                "Apply",
            ),
        ] {
            let q = if self.held == if u == x { -1 } else { 1 } {
                2
            } else {
                0
            };
            block(d, u + q, y + BUTTON_Y + q, 115 - 2 * q, 32 - 2 * q, 16, b);
            txt(d, u, y + BUTTON_Y + 6 + q, 115, 15, c, label, true);
        }
    }
}

#[test]
fn pasted_hex_accepts_shorthand_and_full_codes() {
    assert_eq!(normalize_hex(" #a1c "), Some("AA11CC".into()));
    assert_eq!(normalize_hex("#123abc"), Some("123ABC".into()));
    assert_eq!(normalize_hex("##123abc"), None);
    assert_eq!(normalize_hex("#oops"), None);
}

#[test]
fn edits_hex_at_the_caret_without_changing_the_last_valid_color() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_HOME, VK_RIGHT};
    let mut picker = Picker::new(false, 0x123456);
    picker.edit_key(VK_HOME.into(), false);
    picker.edit_key(VK_RIGHT.into(), true);
    picker.key('a' as u32);
    assert_eq!(picker.rgb, 0xa23456);
    picker.edit_key(VK_DELETE.into(), false);
    assert_eq!(picker.hex, "A3456");
    assert_eq!(picker.key(13), 0);
    assert_eq!(picker.rgb, 0xa23456);
    picker.key('b' as u32);
    assert_eq!(picker.rgb, 0xab3456);
    assert_eq!(picker.key(13), 1);
    picker.key(1);
    picker.key(8);
    assert!(picker.hex.is_empty());
}

fn mix(a: u32, b: u32, coverage: f64) -> u32 {
    let t = (coverage.clamp(0., 1.) * 256.).round() as u32;
    let channel = |mask: u32| (((a & mask) * (256 - t) + (b & mask) * t) >> 8) & mask;
    channel(0xff00ff) | channel(0xff00)
}

impl Picker {
    unsafe fn gradient(&self, d: HDC, x: i32, y: i32, card: u32) {
        use windows_sys::Win32::Foundation::POINT;
        let mut corners = [
            POINT {
                x: x - 10,
                y: y - 9,
            },
            POINT {
                x: x + W + 10,
                y: y + H + 30,
            },
        ];
        if LPtoDP(d, corners.as_mut_ptr(), 2) == 0 {
            return;
        }
        let width = corners[1].x - corners[0].x;
        let height = corners[1].y - corners[0].y;
        if !(1..=4096).contains(&width) || !(1..=2048).contains(&height) {
            return;
        }
        let sx = width as f64 / (W + 20) as f64;
        let sy = height as f64 / (H + 39) as f64;
        let scale = (sx + sy) / 2.;
        let bg = card.swap_bytes() >> 8;
        let mut pixels = vec![bg; (width * height) as usize];
        let w = W as f64;
        let h = H as f64;
        let selectors = [
            (
                0.5 + self.sat * (w - 1.),
                0.5 + (1. - self.val) * (h - 1.),
                self.rgb,
            ),
            (0.5 + self.hue * (w - 1.), h + 16., hsv(self.hue, 1., 1.)),
        ];
        for i in 0..width {
            let u = (i as f64 + 0.5) / sx - 10.;
            let f = ((u - 0.5) / (w - 1.)).clamp(0., 1.);
            let hue = hsv(f, 1., 1.);
            let full = hsv(self.hue, f, 1.);
            for j in 0..height {
                let v = (j as f64 + 0.5) / sy - 9.;
                let (mid, half, color) = if v < h + 4. {
                    (h / 2., h / 2., mix(full, 0, (v - 0.5) / (h - 1.)))
                } else {
                    (h + 16., 8., hue)
                };
                // Distance from the inset rectangle gives rounded corners and a pill-shaped hue bar.
                let dx = ((u - w / 2.).abs() - w / 2. + 8.).max(0.);
                let dy = ((v - mid).abs() - half + 8.).max(0.);
                let mut out = mix(bg, color, 0.5 + scale * (8. - (dx * dx + dy * dy).sqrt()));
                for (cx, cy, fill) in selectors {
                    let dist2 = (u - cx).powi(2) + (v - cy).powi(2);
                    if dist2 <= 100. {
                        let dist = dist2.sqrt();
                        for (radius, col) in [(9., 0x141414), (8., 0xffffff), (6., fill)] {
                            out = mix(out, col, 0.5 + scale * (radius - dist));
                        }
                    }
                }
                pixels[(j * width + i) as usize] = out;
            }
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let saved = SaveDC(d);
        if saved == 0 {
            return;
        }
        SetMapMode(d, MM_TEXT);
        SetViewportOrgEx(d, 0, 0, std::ptr::null_mut());
        SetWindowOrgEx(d, 0, 0, std::ptr::null_mut());
        SetDIBitsToDevice(
            d,
            corners[0].x,
            corners[0].y,
            width as u32,
            height as u32,
            0,
            0,
            0,
            height as u32,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
        RestoreDC(d, saved);
    }
}

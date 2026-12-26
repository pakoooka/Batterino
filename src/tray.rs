use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const CALLBACK: u32 = WM_APP + 77;
static ADDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
thread_local! {
    static ICON: RefCell<HICON> = RefCell::new(null_mut());
    static LAST: RefCell<Option<(bool, usize, usize, Option<u8>, Option<u8>, [u32; 9], String)>> = RefCell::new(None);
    static GEOMETRY: RefCell<(usize, Vec<[u8; 4]>)> = const { RefCell::new((usize::MAX, Vec::new())) };
}

fn rounded(x: f64, y: f64, half_w: f64, half_h: f64, radius: f64) -> bool {
    let dx = (x.abs() - half_w + radius).max(0.);
    let dy = (y.abs() - half_h + radius).max(0.);
    dx * dx + dy * dy <= radius * radius
}

fn pixel(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}

const N: i32 = 128;
const TILE: u8 = 254;
const CLEAR: u8 = 255;

// Each subsample stores the percentage at which it lights up. Reuse these
// coordinates across battery updates and color animations.
fn geometry(style: usize) -> Vec<[u8; 4]> {
    let mut samples = Vec::with_capacity((N * N) as usize);
    for y in 0..N {
        for x in 0..N {
            samples.push(std::array::from_fn(|i| {
                let dx = x as f64 + (i % 2) as f64 * 0.5 + 0.25 - 64.;
                let dy = y as f64 + (i / 2) as f64 * 0.5 + 0.25 - 64.;
                if !rounded(dx, dy, 64., 64., 23.) { return CLEAR; }
                if style == 2 {
                    const BAR_HALF_WIDTH: f64 = 51.;
                    if !rounded(dx, dy - 34., BAR_HALF_WIDTH, 9.5, 9.5) { return TILE; }
                    return ((dx + BAR_HALF_WIDTH) * 100. / (2. * BAR_HALF_WIDTH)) as u8;
                }
                if !(44. * 44. .. 63. * 63.).contains(&(dx * dx + dy * dy)) { return TILE; }
                let tick = (dx.atan2(-dy) / std::f64::consts::TAU).rem_euclid(1.) * 100.;
                if style == 1 && !(0.12..0.88).contains(&tick.fract()) { return TILE; }
                tick as u8
            }));
        }
    }
    samples
}

unsafe fn meter_icon(percent: Option<u8>, visual: Option<u8>, style: usize, colors: [u32; 9]) -> HICON {
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: N, biHeight: -N, biPlanes: 1, biBitCount: 32, ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() || bits.is_null() { return null_mut(); }
    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (N*N) as usize);
    let fill = pixel(colors[6]);
    let tile = pixel(colors[1]);
    let track = pixel(colors[8]);
    let level = super::meter::visible_level(visual.unwrap_or(0) as f64, style);
    let mut palette = [0xff000000 | track; 256];
    palette[..level as usize].fill(0xff000000 | fill);
    palette[TILE as usize] = 0xff000000 | tile;
    palette[CLEAR as usize] = 0;
    GEOMETRY.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != style { *cache = (style, geometry(style)); }
        for (p, samples) in pixels.iter_mut().zip(&cache.1) {
            let [a, b, c, d] = samples.map(|s| palette[s as usize]);
            let avg = |x: u32, y: u32| (x & y) + (((x ^ y) & 0xfefefefe) >> 1);
            *p = avg(avg(a, b), avg(c, d));
        }
    });
    // Render a real bold font into a grayscale mask, then composite it onto the tile.
    {
        let dc = CreateCompatibleDC(null_mut());
        let mut mask_bits = null_mut();
        let text_bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut mask_bits, null_mut(), 0);
        if !dc.is_null() && !text_bitmap.is_null() && !mask_bits.is_null() {
            let mask = std::slice::from_raw_parts_mut(mask_bits.cast::<u32>(), (N*N) as usize);
            mask.fill(0);
            let old = SelectObject(dc, text_bitmap);
            let size = match percent {
                Some(100) => 46,
                Some(0..=9) => 74,
                _ => 60,
            };
            let font = CreateFontW(-size, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY.into(), 0, windows_sys::w!("Segoe UI"));
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0xffffff);
            let mut rect = RECT { left: 2, right: 126, top: 0, bottom: if style == 2 { 88 } else { 126 } };
            let mut text: Vec<u16> = percent.map_or_else(|| "–".to_owned(), |p| p.to_string()).encode_utf16().collect();
            DrawTextW(dc, text.as_mut_ptr(), text.len() as i32, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            GdiFlush();
            for (p, m) in pixels.iter_mut().zip(mask.iter()) {
                let a = m & 255;
                if a != 0 && *p >> 24 == 255 {
                    let text_color = pixel(colors[4]);
                    let blend = |shift: u32| (((*p >> shift) & 255)*(255-a) + ((text_color >> shift) & 255)*a + 127)/255;
                    *p = 0xff000000 | blend(16)<<16 | blend(8)<<8 | blend(0);
                }
            }
            SelectObject(dc, old_font); DeleteObject(font); SelectObject(dc, old);
        }
        if !text_bitmap.is_null() { DeleteObject(text_bitmap); }
        if !dc.is_null() { DeleteDC(dc); }
    }
    let mask = CreateBitmap(N, N, 1, 1, [0u8; 2048].as_ptr().cast());
    let icon = CreateIconIndirect(&ICONINFO { fIcon: 1, hbmColor: bitmap, hbmMask: mask, ..Default::default() });
    DeleteObject(mask); DeleteObject(bitmap);
    icon
}

unsafe fn data(h: HWND, tip: &str, icon: HICON) -> NOTIFYICONDATAW {
    let mut n = NOTIFYICONDATAW::default();
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = h; n.uID = 7; n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = CALLBACK; n.hIcon = icon;
    let mut text: Vec<u16> = tip.encode_utf16().take(127).collect();
    text.push(0); n.szTip[..text.len()].copy_from_slice(&text);
    n
}

pub unsafe fn update(h: HWND, enabled: bool, favorite: usize, style: usize, colors: [u32; 9], rows: &[super::Row]) {
    let device = rows.get(favorite);
    let percent = device.and_then(|r| r.2);
    let visual = device.and_then(|(name, _, p, _)| {
        p.map(|_| super::UI.with(|v| {
            let ui = v.borrow();
            ui.motion.frame(name, *p, ui.motion.phase(std::time::Instant::now())).1.round().clamp(0., 100.) as u8
        }))
    });
    let name = device.map_or("Batterino", |r| r.0.as_str());
    let (favorite, style, cache_colors) = if device.is_some() {
        (favorite, style, colors)
    } else {
        let mut logo_colors = [0; 9];
        logo_colors[0] = colors[0];
        logo_colors[6] = colors[6];
        (usize::MAX, 0, logo_colors)
    };
    if LAST.with(|v| v.borrow().as_ref().is_some_and(|k|
        (k.0, k.1, k.2, k.3, k.4, k.5, k.6.as_str()) == (enabled, favorite, style, percent, visual, cache_colors, name)
    )) { return; }
    let key = (enabled, favorite, style, percent, visual, cache_colors, name.to_owned());
    if !enabled {
        super::popup::close();
        remove(h);
        LAST.with(|v| *v.borrow_mut() = Some(key));
        return;
    }
    let tip = device.map_or_else(|| "Batterino".into(), |(name, _, p, _)|
        p.map_or_else(|| format!("{name}  --"), |v| format!("{name}  {v}%")));
    let icon = if device.is_some() {
        meter_icon(percent, visual, style, colors)
    } else {
        super::appicon::tray_icon(colors[6], colors[0])
    };
    if icon.is_null() { return; }
    let mut n = data(h, &tip, icon);
    let op = if ADDED.load(std::sync::atomic::Ordering::Acquire) { NIM_MODIFY } else { NIM_ADD };
    if Shell_NotifyIconW(op, &mut n) == 0 && (op != NIM_MODIFY || Shell_NotifyIconW(NIM_ADD, &mut n) == 0) {
        DestroyIcon(icon);
        LAST.with(|v| *v.borrow_mut() = None);
        return;
    }
    ADDED.store(true, std::sync::atomic::Ordering::Release);
    LAST.with(|v| *v.borrow_mut() = Some(key));
    ICON.with(|v| { let old = std::mem::replace(&mut *v.borrow_mut(), icon); if !old.is_null() { DestroyIcon(old); } });
}

pub unsafe fn remove(h: HWND) {
    GEOMETRY.with(|v| *v.borrow_mut() = (usize::MAX, Vec::new()));
    LAST.with(|v| *v.borrow_mut() = None);
    if ADDED.swap(false, std::sync::atomic::Ordering::AcqRel) {
        let mut n = data(h, "", null_mut()); Shell_NotifyIconW(NIM_DELETE, &mut n);
    }
    ICON.with(|v| { let old = std::mem::replace(&mut *v.borrow_mut(), null_mut()); if !old.is_null() { DestroyIcon(old); } });
}

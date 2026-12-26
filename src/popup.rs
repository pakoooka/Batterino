use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, RECT, POINT, SIZE},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE};

thread_local! {
    static POP: Cell<HWND> = const { Cell::new(null_mut()) };
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
    static MENU: Cell<bool> = const { Cell::new(false) };
    static GEO: Cell<Geometry> = const { Cell::new(Geometry { width: 0, height: 0, cols: 1, card_w: 0, card_h: 0, content_h: 0 }) };
    static SCROLL: Cell<i32> = const { Cell::new(0) };
    static OUTSIDE: Cell<u32> = const { Cell::new(0) };
    static ENTERED: Cell<bool> = const { Cell::new(false) };
    static BUTTONS: Cell<u8> = const { Cell::new(0) };
    static ANCHOR: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static OPENED: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    static HOVER: Cell<[f64; 2]> = const { Cell::new([0.; 2]) };
    static LAYER: RefCell<Option<Layer>> = const { RefCell::new(None) };
    static HOVER_ANIM: Cell<Option<(Instant, [f64; 2], Option<usize>)>> = const { Cell::new(None) };
}

struct Layer { dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, bits: *mut u32, width: i32, height: i32 }
impl Drop for Layer {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); DeleteObject(self.bitmap); DeleteDC(self.dc); } }
}
impl Layer {
    unsafe fn acquire(width: i32, height: i32) -> Option<Self> {
        if let Some(layer) = LAYER.with(|v| v.borrow_mut().take()) {
            if layer.width == width && layer.height == height { return Some(layer); }
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let dc = CreateCompatibleDC(null_mut());
        if bitmap.is_null() || bits.is_null() || dc.is_null() {
            if !bitmap.is_null() { DeleteObject(bitmap); }
            if !dc.is_null() { DeleteDC(dc); }
            return None;
        }
        let old = SelectObject(dc, bitmap);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        Some(Self { dc, bitmap, old, bits: bits.cast(), width, height })
    }

    unsafe fn present(&self, h: HWND) {
        let mut pos = RECT::default();
        GetWindowRect(h, &mut pos);
        let dst = POINT { x: pos.left, y: pos.top };
        let src = POINT::default();
        let size = SIZE { cx: self.width, cy: self.height };
        let t = OPENED.with(|v| v.get().map_or(1., |at| (at.elapsed().as_secs_f64() / FADE_SECONDS).min(1.)));
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: fade_alpha(t), AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(h, null_mut(), &dst, &size, self.dc, &src, 0, &blend, ULW_ALPHA);
    }
}

const MENU_W: i32 = 218;
const MENU_H: i32 = 88;
const FADE_SECONDS: f64 = super::ANIMATION_SECONDS;
fn fade_alpha(t: f64) -> u8 {
    let t = t.clamp(0., 1.);
    (255. * t * t * (3. - 2. * t)).round() as u8
}

#[test]
fn fade_is_smooth_and_monotonic() {
    assert_eq!(fade_alpha(0.), 0);
    assert_eq!(fade_alpha(0.5), 128);
    assert_eq!(fade_alpha(1.), 255);
    assert!((0..100).all(|i| fade_alpha(i as f64 / 100.) <= fade_alpha((i+1) as f64 / 100.)));
}
fn menu_item(y: i32) -> Option<usize> {
    match y { 6..=41 => Some(0), 47..=82 => Some(1), _ => None }
}

fn action(menu: bool, x: i32, y: i32) -> Option<usize> {
    if menu {
        return (6..MENU_W-6).contains(&x).then(|| menu_item(y)).flatten();
    }
    ((0..38).contains(&y) && (0..geo().width).contains(&x)).then_some(0)
}

fn corner_coverage(x: i32, y: i32, width: i32, height: i32) -> u32 {
    const R: f64 = 14.;
    if (x >= 14 && x < width - 14) || (y >= 14 && y < height - 14) { return 64; }
    let mut count = 0;
    for sy in 0..8 { for sx in 0..8 {
        let px = x as f64 + (sx as f64 + 0.5) / 8.;
        let py = y as f64 + (sy as f64 + 0.5) / 8.;
        let dx = (R - px).max(px - (width as f64 - R)).max(0.);
        let dy = (R - py).max(py - (height as f64 - R)).max(0.);
        if dx*dx + dy*dy <= R*R { count += 1; }
    } }
    count
}

#[test]
fn corners_are_antialiased() {
    assert_eq!(corner_coverage(0, 0, 218, 120), 0);
    assert_eq!(corner_coverage(30, 0, 218, 120), 64);
    assert!((0..14).any(|x| (1..64).contains(&corner_coverage(x, 0, 218, 120))));
    assert_eq!(corner_coverage(3, 3, 218, 120), corner_coverage(214, 116, 218, 120));
}

fn at_tray_anchor(x: i32, y: i32, anchor: (i32, i32)) -> bool {
    (x - anchor.0).abs() <= 28 && (y - anchor.1).abs() <= 28
}

#[test]
fn tray_click_stays_available_for_toggle() {
    assert!(at_tray_anchor(105, 95, (100, 100)));
    assert!(!at_tray_anchor(150, 100, (100, 100)));
}

#[test]
fn menu_hit_areas() {
    assert_eq!(menu_item(2), None);
    assert_eq!(menu_item(20), Some(0));
    assert_eq!(menu_item(44), None);
    assert_eq!(menu_item(65), Some(1));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub width: i32,
    pub height: i32,
    pub cols: i32,
    pub card_w: i32,
    pub card_h: i32,
    pub content_h: i32,
}

pub fn geo() -> Geometry { GEO.with(Cell::get) }
pub fn scroll() -> i32 { SCROLL.with(Cell::get) }

fn geometry(count: usize, style: usize, max_w: i32, max_h: i32) -> Geometry {
    let count = count.max(1).min(i32::MAX as usize / 200) as i32;
    let bar = style == 2;
    let card_w = (if bar { 300 } else { 170 }).min((max_w - 24).max(1));
    let card_h = if bar { 74 } else { 150 };
    let cols = if bar { 1 } else { count.min(2).min(((max_w - 24 + 8) / (card_w + 8)).max(1)) };
    let rows = (count + cols - 1) / cols;
    let width = (24 + cols * card_w + (cols - 1) * 8).min(max_w);
    let content_h = 38 + rows * (card_h + 8) - 8 + 12;
    Geometry { width, height: content_h.min(max_h), cols, card_w, card_h, content_h }
}

#[test]
fn popup_layout_adapts() {
    let rings = geometry(2, 0, 1000, 800);
    let ticks = geometry(2, 1, 1000, 800);
    let bars = geometry(2, 2, 1000, 800);
    assert_eq!(rings.cols, 2);
    assert_eq!(ticks.cols, 2);
    assert_eq!(bars.cols, 1);
    let crowded = geometry(30, 0, 1000, 500);
    assert_eq!(crowded.height, 500);
    assert!(crowded.content_h > crowded.height);
    assert_eq!(geometry(2, 0, 180, 800).cols, 1);
}

pub fn refresh() {
    POP.with(|p| unsafe {
        let h = p.get();
        if h.is_null() { return; }
        if !MENU.with(Cell::get) {
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r) != 0 {
                let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(mon, &mut info) != 0 {
                    let work = info.rcWork;
                    let count = super::DATA.lock().unwrap().len();
                    let style = super::UI.with(|v| v.borrow().s.style);
                    let g = geometry(count, style, (work.right-work.left-16).max(1), (work.bottom-work.top-16).max(1));
                    if g != geo() {
                        GEO.with(|v| v.set(g));
                        SCROLL.with(|v| v.set(v.get().clamp(0, (g.content_h-g.height).max(0))));
                        let x = (r.left).clamp(work.left, (work.right-g.width).max(work.left));
                        let y = (r.bottom-g.height).clamp(work.top, (work.bottom-g.height).max(work.top));
                        SetWindowPos(h, null_mut(), x, y, g.width, g.height, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
            }
        }
        InvalidateRect(h, null(), 0);
    });
}

pub fn visible() -> bool {
    POP.with(|p| !p.get().is_null())
}

pub fn animating() -> bool {
    visible() && (OPENED.with(|v| v.get().is_some()) || HOVER_ANIM.with(|v| v.get().is_some()))
}

fn hover_to(target: Option<usize>) {
    let unchanged = HOVER_ANIM.with(|v| v.get().is_some_and(|(_, _, old)| old == target));
    if unchanged { return; }
    let current = HOVER.with(Cell::get);
    let desired = [target == Some(0), target == Some(1)];
    if current == desired.map(|x| x as u8 as f64) { HOVER_ANIM.with(|v| v.set(None)); return; }
    HOVER_ANIM.with(|v| v.set(Some((Instant::now(), current, target))));
    super::pacing::wake();
}

/// Reuse the rendered bitmap for opacity changes. Redraw only for hover changes.
pub unsafe fn frame() {
    let h = POP.with(Cell::get);
    if h.is_null() { return; }
    let mut redraw = false;
    HOVER_ANIM.with(|v| {
        if let Some((at, from, target)) = v.get() {
            let t = (at.elapsed().as_secs_f64() / 0.14).min(1.);
            let eased = super::ease(t);
            HOVER.with(|levels| levels.set(std::array::from_fn(|i| {
                let to = if target == Some(i) { 1. } else { 0. };
                from[i] + (to - from[i]) * eased
            })));
            if t >= 1. { v.set(None); }
            redraw = true;
        }
    });
    if redraw { InvalidateRect(h, null(), 0); UpdateWindow(h); }
    let fading = OPENED.with(|v| {
        let at = v.get();
        if at.is_some_and(|at| at.elapsed().as_secs_f64() >= FADE_SECONDS) { v.set(None); }
        at.is_some()
    });
    if fading && !redraw { LAYER.with(|v| { if let Some(layer) = v.borrow().as_ref() { layer.present(h); } }); }
}

pub fn close() -> bool {
    POP.with(|p| unsafe {
        let h = p.get();
        if h.is_null() { false } else { DestroyWindow(h); true }
    })
}

unsafe fn buttons() -> u8 {
    ((GetAsyncKeyState(1) < 0) as u8) | (((GetAsyncKeyState(2) < 0) as u8) << 1)
}

pub unsafe fn show(owner: HWND, menu: bool) {
    let same = MENU.with(Cell::get) == menu;
    if close() && same { return; }
    let instance = GetModuleHandleW(null());
    let class = windows_sys::w!("BatterinoPopup");
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class, ..Default::default() };
    RegisterClassW(&wc);
    POP.with(|p| { if !p.get().is_null() { DestroyWindow(p.get()); } });
    OWNER.with(|o| o.set(owner));
    MENU.with(|m| m.set(menu));
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    ANCHOR.with(|v| v.set((pt.x, pt.y)));
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(mon, &mut info);
    let r = info.rcWork;
    let count = super::DATA.lock().unwrap().len();
    let style = super::UI.with(|v| v.borrow().s.style);
    let g = if menu {
        Geometry { width: MENU_W, height: MENU_H, cols: 1, card_w: 0, card_h: 0, content_h: MENU_H }
    } else {
        geometry(count, style, (r.right - r.left - 16).max(1), (r.bottom - r.top - 16).max(1))
    };
    GEO.with(|v| v.set(g));
    SCROLL.with(|v| v.set(0));
    let (width, height) = (g.width, g.height);
    let x = (pt.x + 8).clamp(r.left, (r.right - width).max(r.left));
    let y = (pt.y - height - 8).clamp(r.top, (r.bottom - height).max(r.top));
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED, class, windows_sys::w!("Batterino"), WS_POPUP, x, y, width, height, null_mut(), null_mut(), instance, null());
    if h.is_null() { return; }
    POP.with(|p| p.set(h));
    OUTSIDE.with(|v| v.set(0));
    ENTERED.with(|v| v.set(false));
    BUTTONS.with(|v| v.set(buttons()));
    OPENED.with(|v| v.set(Some(std::time::Instant::now())));
    HOVER.with(|v| v.set([0.; 2]));
    HOVER_ANIM.with(|v| v.set(None));
    ShowWindow(h, SW_SHOWNOACTIVATE);
    InvalidateRect(h, null(), 0);
    UpdateWindow(h);
    SetTimer(h, 1, 40, None);
    super::pacing::wake();
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_MOUSEMOVE => {
            ENTERED.with(|v| v.set(true));
            OUTSIDE.with(|v| v.set(0));
            let menu = MENU.with(Cell::get);
            let target = action(menu, l as i16 as i32, (l >> 16) as i16 as i32);
            if target.is_some() { SetCursor(LoadCursorW(null_mut(), IDC_HAND)); }
            if !menu { return 0; }
            let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut track);
            hover_to(target);
            0
        }
        0x02A3 if MENU.with(Cell::get) => {
            hover_to(None);
            0
        }
        WM_MOUSEWHEEL if !MENU.with(Cell::get) => {
            let g = geo();
            let delta = (w >> 16) as i16 as i32;
            SCROLL.with(|v| v.set((v.get() - delta / 2).clamp(0, (g.content_h - g.height).max(0))));
            InvalidateRect(h, null(), 0);
            0
        }
        WM_TIMER if w == 1 => {
            let mut pt = POINT::default();
            let mut r = RECT::default();
            GetCursorPos(&mut pt);
            GetWindowRect(h, &mut r);
            let outside = pt.x < r.left || pt.x >= r.right || pt.y < r.top || pt.y >= r.bottom;
            let at_tray = ANCHOR.with(|v| at_tray_anchor(pt.x, pt.y, v.get()));
            if !outside { ENTERED.with(|v| v.set(true)); }
            let ticks = OUTSIDE.with(|v| {
                let n = if outside && !at_tray { v.get().saturating_add(1) } else { 0 };
                v.set(n); n
            });
            let down = buttons();
            let clicked = BUTTONS.with(|v| { let pressed = down & !v.get() != 0; v.set(down); pressed });
            if outside && !at_tray && (clicked || ENTERED.with(Cell::get) && ticks >= 5) { DestroyWindow(h); }
            0
        }
        WM_DESTROY => {
            KillTimer(h, 1); POP.with(|p| p.set(null_mut()));
            LAYER.with(|v| *v.borrow_mut() = None);
            OPENED.with(|v| v.set(None)); HOVER_ANIM.with(|v| v.set(None));
            0
        }
        WM_LBUTTONUP => {
            let menu = MENU.with(Cell::get);
            let y = (l >> 16) as i16 as i32;
            let owner = OWNER.with(Cell::get);
            if let Some(item) = action(menu, l as i16 as i32, y) {
                DestroyWindow(h);
                if item == 0 {
                    if IsIconic(owner) != 0 { ShowWindow(owner, SW_RESTORE); }
                    else { ShowWindow(owner, SW_SHOW); }
                    SetForegroundWindow(owner);
                }
                else { PostMessageW(owner, super::EXIT_APP, 0, 0); }
            }
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let width = r.right;
            let height = r.bottom;
            if width <= 0 || height <= 0 { EndPaint(h, &ps); return 0; }
            let Some(layer) = Layer::acquire(width, height) else {
                EndPaint(h, &ps); return 0;
            };
            let d = layer.dc;
            let [bg, card, raised, border, fg, muted, ac, _, track] = super::UI.with(|v| v.borrow().colors());
            if MENU.with(Cell::get) {
                let panel = super::mix(bg, card, 0.75);
                super::block(d, 0, 0, r.right, r.bottom, 0, panel);
                super::block(d, 12, 44, r.right-24, 1, 0, border);
                let hover = HOVER.with(Cell::get);
                for (i, (y, label)) in [(6, "Open Batterino"), (47, "Exit")].into_iter().enumerate() {
                    if hover[i] > 0. { super::block(d, 6, y, r.right-12, 36, 12, super::mix(panel, raised, hover[i])); }
                    super::txt(d, 16, y+7, r.right-32, 17, fg, label, false);
                }
            } else {
                super::block(d, 0, 0, r.right, r.bottom, 0, bg);
                super::icons::badge(d, 12, 5, 26, ac, bg, false);
                super::txt(d, 46, 6, 200, 17, fg, "Batterino", false);
                let g = geo();
                let offset = scroll();
                let (style, phase) = super::UI.with(|v| {
                    let ui = v.borrow();
                    (ui.s.style, ui.motion.phase(std::time::Instant::now()))
                });
                let rows = super::DATA.lock().unwrap().clone();
                let saved = SaveDC(d);
                IntersectClipRect(d, 0, 38, r.right, r.bottom);
                if rows.is_empty() { super::txt(d, 12, 46, width - 24, 14, muted, "No visible devices", true); }
                for (i, (name, _, p, _)) in rows.iter().enumerate() {
                    let x = 12 + (i as i32 % g.cols) * (g.card_w + 8);
                    let y = 38 + (i as i32 / g.cols) * (g.card_h + 8) - offset;
                    if y + g.card_h < 38 || y >= r.bottom { continue; }
                    let (from, level) = super::UI.with(|v| v.borrow().motion.frame(name, *p, phase));
                    super::block(d, x, y, g.card_w, g.card_h, 20, border);
                    super::block(d, x+1, y+1, g.card_w-2, g.card_h-2, 19, card);
                    if style == 2 {
                        super::txt(d, x+12, y+6, g.card_w-92, 16, fg, name, false);
                        super::digits::number(d, x+g.card_w-40, y+20, 36, 20, fg, from, *p, phase);
                        let bw = g.card_w-28;
                        super::block(d, x+14, y+46, bw, 10, 10, track);
                        super::block(d, x+14, y+46, (bw as f64 * super::meter::visible_level(level, 2) / 100.).round() as i32, 10, 10, ac);
                    } else {
                        let cx = x + g.card_w/2;
                        super::meter::ring_with_ticks(d, cx, y+63, 47, level, ac, track, style, card, 100);
                        super::digits::number(d, cx, y+63, 45, 28, fg, from, *p, phase);
                        super::txt(d, x+8, y+121, g.card_w-16, 16, fg, name, true);
                    }
                }
                RestoreDC(d, saved);
            }
            GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(layer.bits, (width * height) as usize);
            for pixel in pixels.iter_mut() { *pixel |= 0xff000000; }
            // Only the four rounded corners need fractional alpha.
            let inset = 14.min(height / 2);
            let side = 14.min(width / 2);
            for y in (0..inset).chain(height-inset..height) {
                for x in (0..side).chain(width-side..width) {
                let p = &mut pixels[(y * width + x) as usize];
                let n = corner_coverage(x, y, width, height);
                let a = (n * 255 + 32) / 64;
                let scale = |shift: u32| (((*p >> shift) & 255) * a + 127) / 255;
                *p = (a << 24) | (scale(16) << 16) | (scale(8) << 8) | scale(0);
            } }
            layer.present(h);
            LAYER.with(|v| *v.borrow_mut() = Some(layer));
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}

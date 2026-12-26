use super::{close_running_app, install, install_dir, surface, uninstall};
use std::{cell::RefCell, ptr::{null, null_mut}, time::Instant};
use windows_sys::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Registry::*}, UI::{Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE, SetCapture, ReleaseCapture}, WindowsAndMessaging::*}}};

const W: i32 = 500;
const H: i32 = 366;
const DURATION: f64 = 1.10;
const OPEN_FADE_SECONDS: f64 = 0.16;
const OPEN_FADE_TIMER: usize = 2;
const LABELS: [&str; 4] = ["Desktop shortcut", "Start menu shortcut", "Open Batterino after installation", "Start Batterino at login"];

struct State {
    opening: Option<Instant>,
    light: bool,
    uninstall: bool,
    checks: [bool; 4],
    hover: Option<usize>,
    pressed: Option<usize>,
    focus: usize,
    keyboard: bool,
    levels: [f64; 7],
    animation: Option<(Instant, [f64; 7])>,
    installing: Option<Instant>,
    warnings: Vec<String>,
}
impl Default for State {
    fn default() -> Self {
        Self { opening: None, light: true, uninstall: false, checks: [true, true, true, false], hover: None, pressed: None, focus: 4, keyboard: false,
            levels: [0.; 7], animation: None, installing: None, warnings: Vec::new() }
    }
}
thread_local! { static UI: RefCell<State> = RefCell::new(State::default()); }

#[link(name = "user32")]
extern "system" {
    fn GetDpiForSystem() -> u32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
}
#[link(name = "dwmapi", kind = "raw-dylib")]
extern "system" { fn DwmSetWindowAttribute(h: HWND, attr: u32, value: *const u32, size: u32) -> i32; }

fn rgb(c: u32) -> u32 { c.swap_bytes() >> 8 }
fn mix(a: u32, b: u32, t: f64) -> u32 {
    [0, 8, 16].into_iter().fold(0, |v, shift| {
        let x = ((a >> shift) & 255) as f64;
        let y = ((b >> shift) & 255) as f64;
        v | (((x + (y - x) * t).round() as u32) << shift)
    })
}
unsafe fn windows_light() -> bool {
    let mut value = 1u32;
    let mut size = 4;
    let status = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, null_mut(), (&mut value as *mut u32).cast(), &mut size);
    status != 0 || value != 0
}
unsafe fn title(h: HWND, light: bool) {
    let dark = (!light) as u32;
    let color = rgb(if light { 0xf6f7f8 } else { 0x191b1d });
    DwmSetWindowAttribute(h, 20, &dark, 4);
    DwmSetWindowAttribute(h, 35, &color, 4);
    DwmSetWindowAttribute(h, 33, &2, 4);
    DwmSetWindowAttribute(h, 34, &rgb(if light { 0xd4d8dc } else { 0x383c40 }), 4);
}
unsafe fn box_at(d: HDC, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32) {
    let brush = CreateSolidBrush(color);
    let old = SelectObject(d, brush);
    RoundRect(d, x, y, x+w, y+h, radius, radius);
    SelectObject(d, old); DeleteObject(brush);
}
unsafe fn text(d: HDC, x: i32, y: i32, w: i32, h: i32, size: i32, weight: i32, color: u32, label: &str, center: bool) {
    let font = CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY as u32, 0, w!("Segoe UI"));
    let old = SelectObject(d, font);
    SetTextColor(d, color);
    let mut r = RECT { left: x, top: y, right: x+w, bottom: y+h };
    let mut chars: Vec<u16> = label.encode_utf16().collect();
    DrawTextW(d, chars.as_mut_ptr(), chars.len() as i32, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | if center { DT_CENTER } else { DT_LEFT });
    SelectObject(d, old); DeleteObject(font);
}
fn hit(x: i32, y: i32) -> Option<usize> {
    if (456..496).contains(&x) && (4..34).contains(&y) { return Some(5); }
    for i in 0..4 { if (24..476).contains(&x) && (154 + i as i32*36..188 + i as i32*36).contains(&y) { return Some(if i == 3 { 6 } else { i }); } }
    if (282..366).contains(&x) && (310..348).contains(&y) { Some(3) }
    else if (374..476).contains(&x) && (310..348).contains(&y) { Some(4) } else { None }
}
fn hover(h: HWND, target: Option<usize>) {
    UI.with(|v| {
        let mut s = v.borrow_mut();
        if s.hover != target && s.installing.is_none() {
            s.hover = target;
            s.animation = Some((Instant::now(), s.levels));
            unsafe { SetTimer(h, 1, 16, None); }
        }
    });
}
unsafe fn message(h: HWND, msg: &str, flags: u32) -> i32 {
    let text: Vec<u16> = msg.encode_utf16().chain(Some(0)).collect();
    MessageBoxW(h, text.as_ptr(), w!("Batterino Setup"), flags)
}
unsafe fn draw(d: HDC, s: &State) {
    let (bg, panel, border, fg, muted, accent, ink) = if s.light {
        (0xf6f7f8, 0xffffff, 0xdde1e4, 0x171b1e, 0x59636a, 0x00b94f, 0x062311)
    } else { (0x202225, 0x292c30, 0x3c4146, 0xf4f5f6, 0xb0b8bd, 0x00cf58, 0x082113) };
    let (bg, panel, border, fg, muted, accent, ink) = (rgb(bg), rgb(panel), rgb(border), rgb(fg), rgb(muted), rgb(accent), rgb(ink));
    SetBkMode(d, TRANSPARENT as i32);
    box_at(d, 0, 0, W+1, H+1, 0, bg);
    text(d, 18, 3, 300, 30, 13, 600, muted, if s.uninstall { "Batterino Uninstaller" } else { "Batterino Setup" }, false);
    if s.levels[5] > 0. { box_at(d, 458, 5, 36, 28, 8, mix(bg, border, s.levels[5])); }
    let pen = CreatePen(PS_SOLID, 2, muted);
    let old = SelectObject(d, pen);
    MoveToEx(d, 472, 15, null_mut()); LineTo(d, 482, 25);
    MoveToEx(d, 482, 15, null_mut()); LineTo(d, 472, 25);
    SelectObject(d, old); DeleteObject(pen);
    box_at(d, 24, 52, 60, 60, 16, panel);
    let instance = GetModuleHandleW(null());
    let icon = LoadIconW(instance, 1usize as _);
    if !icon.is_null() { DrawIconEx(d, 30, 58, icon, 48, 48, 0, null_mut(), DI_NORMAL); }
    text(d, 98, 53, 378, 34, 26, 700, fg,
        if s.uninstall { if s.installing.is_some() { "Removing Batterino" } else { "Uninstall Batterino" } }
        else if s.installing.is_some() { "Installing Batterino" } else { "Install Batterino" }, false);
    text(d, 98, 87, 378, 24, 15, 400, muted,
        if s.uninstall { "Remove Batterino from this computer" } else { "Battery status for your devices" }, false);
    if let Some(at) = s.installing {
        let t = (at.elapsed().as_secs_f64() / DURATION).clamp(0., 1.);
        let p = t*t*(3.-2.*t);
        text(d, 24, 148, 450, 25, 16, 600, fg, if s.uninstall { "Uninstalling files" } else { "Installing files" }, false);
        box_at(d, 24, 185, 452, 10, 10, border);
        if p > 0. { box_at(d, 24, 185, (452.*p).round().max(2.) as i32, 10, 10, accent); }
        text(d, 24, 205, 450, 24, 14, 600, muted, &format!("{}%", (p*100.).round() as u32), false);
        return;
    }
    text(d, 24, 124, 452, 25, 14, 600, muted, if s.uninstall { "UNINSTALL OPTIONS" } else { "OPTIONS" }, false);
    let labels: &[&str] = if s.uninstall { &["Remove saved settings and preferences"] } else { &LABELS };
    for (i, label) in labels.iter().enumerate() {
        let y = 154 + i as i32*36;
        let id = if i == 3 { 6 } else { i };
        let hover = s.levels[id];
        box_at(d, 24, y, 452, 34, 9, mix(panel, border, hover * 0.55));
        if s.keyboard && s.focus == id {
            box_at(d, 25, y+1, 450, 32, 8, mix(panel, border, 0.4));
        }
        let edge = if s.checks[i] { accent } else { border };
        box_at(d, 34, y+7, 20, 20, 6, edge);
        box_at(d, 36, y+9, 16, 16, 4, if s.checks[i] { accent } else { panel });
        if s.checks[i] {
            let pen = CreatePen(PS_SOLID, 2, ink);
            let old = SelectObject(d, pen);
            MoveToEx(d, 38, y+17, null_mut()); LineTo(d, 42, y+21); LineTo(d, 50, y+12);
            SelectObject(d, old); DeleteObject(pen);
        }
        text(d, 66, y, 400, 34, 16, 500, fg, label, false);
    }
    if s.keyboard && s.focus == 4 { box_at(d, 372, 308, 106, 42, 11, fg); }
    if s.keyboard && s.focus == 3 { box_at(d, 280, 308, 88, 42, 11, fg); }
    box_at(d, 282, 310, 84, 38, 9, mix(bg, border, s.levels[3] * 0.6));
    box_at(d, 374, 310, 102, 38, 9, mix(accent, ink, s.levels[4] * 0.12));
    text(d, 282, 310, 84, 38, 15, 500, muted, "Cancel", true);
    text(d, 374, 310, 102, 38, 16, 700, ink, if s.uninstall { "Uninstall" } else { "Install" }, true);
}

unsafe fn begin(h: HWND) {
    let uninstall_mode = UI.with(|v| v.borrow().uninstall);
    if uninstall_mode {
        UI.with(|v| { let mut s = v.borrow_mut(); s.installing = Some(Instant::now()); s.animation = None; });
        InvalidateRect(h, null(), 0); UpdateWindow(h);
        SetTimer(h, 1, 16, None);
        return;
    }
    if let Err(error) = close_running_app() {
        message(h, error, MB_OK | MB_ICONERROR);
        return;
    }
    let checks = UI.with(|v| v.borrow().checks);
    UI.with(|v| { let mut s = v.borrow_mut(); s.installing = Some(Instant::now()); s.animation = None; });
    InvalidateRect(h, null(), 0); UpdateWindow(h);
    match install(checks[0], checks[1], checks[3]) {
        Ok(warnings) => {
            UI.with(|v| { let mut s = v.borrow_mut(); s.warnings = warnings; s.installing = Some(Instant::now()); });
            SetTimer(h, 1, 16, None);
        }
        Err(e) => {
            UI.with(|v| v.borrow_mut().installing = None);
            message(h, &e, MB_OK | MB_ICONERROR); InvalidateRect(h, null(), 0);
        }
    }
}
unsafe fn activate(h: HWND, id: usize) {
    if UI.with(|v| v.borrow().uninstall) && matches!(id, 1 | 2 | 6) { return; }
    match id {
        0..=2 | 6 => { let index = if id == 6 { 3 } else { id }; UI.with(|v| { let mut s = v.borrow_mut(); s.checks[index] = !s.checks[index]; }); InvalidateRect(h, null(), 0); }
        3 => { DestroyWindow(h); }
        4 => begin(h),
        5 => { DestroyWindow(h); }
        _ => {}
    }
}
unsafe fn point(h: HWND, l: isize) -> Option<usize> {
    let mut r = RECT::default(); GetClientRect(h, &mut r);
    if r.right <= 0 || r.bottom <= 0 { return None; }
    let x = (l as i16 as i32) * W / r.right;
    let y = ((l >> 16) as i16 as i32) * H / r.bottom;
    hit(x, y)
}
unsafe extern "system" fn proc(h: HWND, m: u32, wparam: usize, l: isize) -> isize {
    match m {
        WM_CREATE => { let light = windows_light(); UI.with(|v| v.borrow_mut().light = light); title(h, light); 0 }
        WM_NCCALCSIZE => 0,
        WM_NCPAINT => 0,
        WM_NCACTIVATE => 1,
        WM_NCHITTEST => {
            let mut p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            ScreenToClient(h, &mut p);
            let mut r = RECT::default(); GetClientRect(h, &mut r);
            let x = if r.right > 0 { p.x * W / r.right } else { 0 };
            let y = if r.bottom > 0 { p.y * H / r.bottom } else { 0 };
            if y < 36 && x < 456 { HTCAPTION as isize } else { HTCLIENT as isize }
        }
        WM_SETTINGCHANGE | 0x031a => { let light = windows_light(); UI.with(|v| v.borrow_mut().light = light); title(h, light); InvalidateRect(h, null(), 0); 0 }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            let target = point(h, l);
            if target.is_some() { SetCursor(LoadCursorW(null_mut(), IDC_HAND)); }
            hover(h, target); 0
        }
        0x02a3 => { hover(h, None); 0 }
        WM_LBUTTONDOWN => {
            if UI.with(|v| v.borrow().installing.is_none()) {
                let id = point(h, l);
                UI.with(|v| { let mut s = v.borrow_mut(); s.keyboard = false; s.pressed = id; if let Some(i) = id { s.focus = i; } });
                SetCapture(h); InvalidateRect(h, null(), 0);
            } 0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let pressed = UI.with(|v| v.borrow_mut().pressed.take());
            if let Some(id) = pressed.filter(|id| Some(*id) == point(h, l)) { activate(h, id); }
            0
        }
        WM_KEYDOWN => {
            if UI.with(|v| v.borrow().installing.is_some()) { return 0; }
            UI.with(|v| v.borrow_mut().keyboard = true);
            match wparam as u32 {
                9 => { UI.with(|v| { let mut s = v.borrow_mut(); s.focus = if s.uninstall { match s.focus { 0 => 4, 4 => 3, _ => 0 } } else { match s.focus { 0 => 1, 1 => 2, 2 => 6, 6 => 4, 4 => 3, _ => 0 } }; }); InvalidateRect(h, null(), 0); }
                32 => { let id = UI.with(|v| v.borrow().focus); activate(h, id); }
                13 => { let id = UI.with(|v| v.borrow().focus); activate(h, id); }
                27 => { DestroyWindow(h); }
                _ => {}
            } 0
        }
        WM_TIMER if wparam == OPEN_FADE_TIMER => {
            let opening = UI.with(|v| v.borrow().opening);
            if let Some(started) = opening {
                let progress = (started.elapsed().as_secs_f64() / OPEN_FADE_SECONDS).min(1.0);
                let opacity = 1.0 - (1.0 - progress).powi(3);
                SetLayeredWindowAttributes(h, 0, (255.0 * opacity).round() as u8, LWA_ALPHA);
                if progress >= 1.0 {
                    KillTimer(h, OPEN_FADE_TIMER);
                    UI.with(|v| v.borrow_mut().opening = None);
                    let style = GetWindowLongW(h, GWL_EXSTYLE);
                    SetWindowLongW(h, GWL_EXSTYLE, style & !(WS_EX_LAYERED as i32));
                    RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW | RDW_FRAME);
                }
            }
            0
        }
        WM_TIMER if wparam == 1 => {
            let mut active = false;
            let mut complete = false;
            UI.with(|v| {
                let mut s = v.borrow_mut();
                if let Some((at, from)) = s.animation {
                    let t = (at.elapsed().as_secs_f64()/0.14).min(1.);
                    let t = t*t*(3.-2.*t);
                    s.levels = std::array::from_fn(|i| from[i] + ((s.hover == Some(i)) as u8 as f64 - from[i])*t);
                    if t >= 1. { s.animation = None; } else { active = true; }
                }
                if let Some(at) = s.installing { if at.elapsed().as_secs_f64() >= DURATION { complete = true; } else { active = true; } }
            });
            if complete {
                KillTimer(h, 1);
                let (uninstall_mode, remove_settings, launch, mut warnings) = UI.with(|v| { let mut s = v.borrow_mut(); (s.uninstall, s.checks[0], s.checks[2], std::mem::take(&mut s.warnings)) });
                if uninstall_mode {
                    if !uninstall::start(remove_settings) {
                        UI.with(|v| v.borrow_mut().installing = None);
                        InvalidateRect(h, null(), 0);
                        return 0;
                    }
                    DestroyWindow(h);
                    return 0;
                }
                if launch && install_dir().and_then(|p| std::process::Command::new(p.join("Batterino.exe")).spawn().map(|_| ()).map_err(|e| e.to_string())).is_err() { warnings.push("Batterino could not be opened.".into()); }
                if !warnings.is_empty() { message(h, &warnings.join("\n"), MB_OK | MB_ICONWARNING); }
                DestroyWindow(h);
            } else {
                if !active { KillTimer(h, 1); }
                InvalidateRect(h, null(), 0);
            } 0
        }
        WM_CLOSE => { if UI.with(|v| v.borrow().installing.is_none()) { DestroyWindow(h); } 0 }
        WM_DESTROY => { KillTimer(h, 1); KillTimer(h, OPEN_FADE_TIMER); surface::release(); PostQuitMessage(0); 0 }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default(); let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default(); GetClientRect(h, &mut r);
            if r.right > 0 && r.bottom > 0 { surface::paint(dc, r.right, r.bottom, W, H, false, |d| UI.with(|v| draw(d, &v.borrow()))); }
            EndPaint(h, &ps); 0
        }
        _ => DefWindowProcW(h, m, wparam, l),
    }
}

pub unsafe fn run(uninstall_mode: bool) {
    UI.with(|v| { let mut s = v.borrow_mut(); s.uninstall = uninstall_mode; if uninstall_mode { s.checks[0] = false; s.focus = 4; } else { s.checks[3] = super::settings::load().startup; } });
    const PER_MONITOR_AWARE_V2: isize = -4;
    SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2);
    let com = windows_sys::Win32::System::Com::CoInitializeEx(null(), 2);
    if com < 0 { return; }
    let instance = GetModuleHandleW(null());
    let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, hIcon: LoadIconW(instance, 1usize as _), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: if uninstall_mode { w!("BatterinoUninstaller") } else { w!("BatterinoSetup") }, ..Default::default() };
    if RegisterClassW(&class) != 0 {
        // SPI_GETWORKAREA uses the primary display, as does GetDpiForSystem.
        let scale = GetDpiForSystem() as f64 / 96.;
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let width = (W as f64*scale).round() as i32;
        let height = (H as f64*scale).round() as i32;
        let mut area = RECT::default(); SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let h = CreateWindowExW(WS_EX_APPWINDOW, class.lpszClassName, if uninstall_mode { w!("Batterino Uninstaller") } else { w!("Batterino Setup") }, style, (area.left+area.right-width)/2, (area.top+area.bottom-height)/2, width, height, null_mut(), null_mut(), instance, null());
        if !h.is_null() {
            const TRANSITIONS_FORCED_DISABLED: u32 = 3;
            DwmSetWindowAttribute(h, TRANSITIONS_FORCED_DISABLED, &1, 4);
            let mut animations = 0i32;
            if SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut animations as *mut i32).cast(), 0) != 0
                && animations != 0
            {
                let style = GetWindowLongW(h, GWL_EXSTYLE);
                SetWindowLongW(h, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
                if SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA) != 0
                    && SetTimer(h, OPEN_FADE_TIMER, 15, None) != 0
                {
                    UI.with(|v| v.borrow_mut().opening = Some(Instant::now()));
                } else {
                    SetWindowLongW(h, GWL_EXSTYLE, style);
                }
            }
            // Set the initial show state explicitly instead of inheriting the launcher's.
            SetWindowPos(h, null_mut(), 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_SHOWWINDOW);
            UpdateWindow(h);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
    }
    windows_sys::Win32::System::Com::CoUninitialize();
}

#[test]
fn option_hit_areas() {
    assert_eq!(hit(40, 168), Some(0));
    assert_eq!(hit(40, 204), Some(1));
    assert_eq!(hit(40, 240), Some(2));
    assert_eq!(hit(420, 325), Some(4));
    assert_eq!(hit(320, 325), Some(3));
    assert_eq!(hit(478, 18), Some(5));
    assert_eq!(hit(250, 280), Some(6));
}

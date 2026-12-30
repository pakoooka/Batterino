#![windows_subsystem = "windows"]
mod bt;
mod peripheral;
mod audio_ids;
mod keyboard_ids;
mod mouse_ids;
mod hid_battery;
mod device_order;
mod tray;
mod popup;
use std::{
    ptr::*,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE, VK_SHIFT};
const MOUSE_LEAVE: u32 = 0x02A3;
type Row = (String, String, Option<u8>, &'static str);
type Reading = (String, u8, &'static str, &'static str);
// Reuse the same snapshot for every tray and popup animation frame.
static DATA: LazyLock<Mutex<Arc<Vec<Row>>>> = LazyLock::new(Default::default);
static DISCOVERED: Mutex<Vec<Row>> = Mutex::new(Vec::new());
const RESTORE_DEVICES: usize = 305;
const HIDE_DEVICE: usize = 1000;
const FAVORITE_DEVICE: usize = 10000;
const UNLOCK_DEVICE: usize = 20000;
const DEVICE_DRAG_TIMER: usize = 12;
struct DeviceDrag {
    name: String,
    start: Instant,
    origin: (i32, i32),
    pointer: (i32, i32),
    scroll: i32,
    pickup_offset: (i32, i32),
}
static MANUAL: AtomicBool = AtomicBool::new(false);
static REFRESH: AtomicBool = AtomicBool::new(false);
static MONITOR: std::sync::OnceLock<thread::Thread> = std::sync::OnceLock::new();

fn request_refresh() {
    REFRESH.store(true, Ordering::Release);
    if let Some(worker) = MONITOR.get() {
        worker.unpark();
    }
}

#[derive(Default)]
struct Trend {
    previous: Option<u8>,
    change: Option<(bool, Instant)>,
}
impl Trend {
    fn status(&mut self, p: u8, cable: bool, now: Instant) -> &'static str {
        let old = self.previous.replace(p);
        if cable {
            self.change = None;
            return "Charging";
        }
        if p == 0 { return "Not responding"; }
        if p == 100 { self.change = None; return "On battery"; }
        if let Some(old) = old.filter(|v| *v != p) {
            self.change = Some((p > old, now))
        }
        // The dongle provides level, not wall power. A flat reading is inconclusive.
        match self.change {
            Some((up, at)) if now.duration_since(at) < Duration::from_secs(360) => {
                if up { "Charging" } else { "On battery" }
            }
            _ => "On battery",
        }
    }
}
#[test]
fn headset_status() {
    let mut t = Trend::default();
    let now = Instant::now();
    assert_eq!(t.status(55, false, now), "On battery");
    assert_eq!(t.status(55, false, now), "On battery");
    assert_eq!(t.status(60, false, now), "Charging");
    let later = now + Duration::from_secs(361);
    assert_eq!(t.status(60, false, later), "On battery");
    assert_eq!(t.status(55, false, later), "On battery");
    assert_eq!(t.status(55, true, later), "Charging");
    assert_eq!(t.status(100, false, later), "On battery");
}
fn monitor(hwnd: usize) {
    MONITOR.get_or_init(thread::current);
    let mut trend = Trend::default();
    let mut first_scan = true;
    let mut bt = bt::Scanner::default();
    let mut bluetooth = Vec::new();
    let mut g2 = None;

    loop {
        REFRESH.swap(false, Ordering::Acquire);
        let manual = MANUAL.swap(false, Ordering::AcqRel);
        let start = Instant::now();
        let mut rows = vec![];
        let mut headset = None;
        let classic = unsafe { bt::classic_connections() };
        let mut standard = Vec::new();
        if let Ok(api) = hidapi::HidApi::new() {
            standard = hid_battery::scan_with_presence(&api, &classic);
            if !lemokey::g2_present(&api) { g2 = None; }
            if let Some(reading) = lemokey::g2_battery(&api) { g2 = Some(reading); }
            if let Some((level, status)) = g2 {
                rows.push(("Lemokey G2".into(), status.into(), Some(level), "mouse"));
            }
            for i in api.device_list() {
                match (i.vendor_id(), i.product_id()) {
                    (0xecb, 0x2088) if i.usage_page() == 0xff13 => {
                        headset = Some(i.open_device(&api).ok());
                    }
                    _ => {}
                }
            }
        }
        // Reopen on each scan. Feature 0x68 is the radio link, 0x49 the battery.
        // Input report 8 only arrives when the headset broadcasts a change.

        if let Some(ref device) = headset {
            let (status, level) = match device.as_ref().map(jbl) {
                Some((Some(1), Some(p))) => (trend.status(p, false, start), Some(p)),
                Some((Some(0), _)) => ("Disconnected", None),
                _ => ("Not responding", None),
            };
            if level.is_none() {
                trend = Trend::default();
            }
            if status != "Disconnected" {
                rows.insert(0, ("JBL Quantum 910".into(), status.into(), level, "headphones"));
            }
        }
        if headset.is_none() {
            trend = Trend::default();
        }
        if let Some(readings) = bt.scan(&classic) { bluetooth = readings; }
        append_readings(&mut rows, bluetooth.clone());
        append_readings(&mut rows, standard);
        let changed = {
            let mut data = DISCOVERED.lock().unwrap();
            if *data != rows {
                *data = rows;
                true
            } else {
                false
            }
        };
        if changed || manual || first_scan {
            first_scan = false;
            unsafe {
                PostMessageW(hwnd as _, WM_APP, manual as usize, 0);
            }
        }
        // Sleep until the next scan unless a device changes or Refresh is clicked.
        let interval = Duration::from_secs(5);
        while !REFRESH.load(Ordering::Acquire) {
            let Some(remaining) = interval.checked_sub(start.elapsed()) else { break };
            thread::park_timeout(remaining);
        }
    }
}
fn append_readings(rows: &mut Vec<Row>, readings: Vec<Reading>) {
    let existing = rows.len();
    for (name, level, kind, status) in readings {
        let name = name.replace(['\n', '\r'], " ");
        if level > 100 { continue; }
        if let Some(row) = rows[..existing].iter_mut().find(|row| row.0.eq_ignore_ascii_case(&name)) {
            if row.3 == "device" { row.3 = kind; }
            if row.1 == "Connected" && status != "Connected" {
                row.1 = status.into();
                row.2 = Some(level);
            }
            continue;
        }
        let mut label = name.clone();
        let mut number = 1;
        while rows.iter().any(|row| row.0 == label) {
            number += 1;
            label = format!("{name} ({number})");
        }
        rows.push((label, status.into(), Some(level), kind));
    }
}

#[test]
fn duplicate_devices_and_sources() {
    let mut rows = vec![];
    append_readings(&mut rows, vec![("Mouse".into(), 76, "mouse", "Connected"), ("Mouse".into(), 42, "mouse", "Connected")]);
    append_readings(&mut rows, vec![("Mouse".into(), 76, "mouse", "Connected"), ("Unknown".into(), 255, "device", "Connected")]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].0, "Mouse (2)");
    append_readings(&mut rows, vec![("Mouse".into(), 80, "mouse", "Charging")]);
    assert_eq!((&*rows[0].1, rows[0].2), ("Charging", Some(80)));
}

#[test]
#[ignore = "requires connected hardware"]
fn connected_battery_scan() {
    let api = hidapi::HidApi::new().unwrap();
    let mut rows = vec![];
    append_readings(&mut rows, bt::Scanner::default().scan(&unsafe { bt::classic_connections() }).unwrap_or_default());
    append_readings(&mut rows, hid_battery::scan_api(&api));
    println!("Standard battery readings: {rows:?}");
    for info in api.device_list() {
        if matches!(info.vendor_id(), 0xecb | 0x362d | 0x3434) && info.interface_number() == 4 {
            println!("Receiver: {:04x} {:04x}", info.vendor_id(), info.product_id());
        }
    }
}

fn jbl(d: &hidapi::HidDevice) -> (Option<u8>, Option<u8>) {
    let read = |id: u8| {
        let mut buf = [0u8; 512];
        buf[0] = id;
        let n = d.get_feature_report(&mut buf).ok()?;
        (n >= 2 && buf[0] == id).then_some(buf[1])
    };
    let link = read(0x68);
    let power = if link == Some(1) {
        read(0x49).filter(|v| *v <= 100)
    } else {
        None
    };
    (link, power)
}

mod lemokey;
mod brand_mark;
mod appicon;
mod digits;
mod icons;
mod meter;
mod order;
mod pacing;
mod picker;
mod surface;
mod transition;
const ANIMATION_DURATION: Duration = Duration::from_millis(350);
const ANIMATION_SECONDS: f64 = ANIMATION_DURATION.as_secs_f64();
#[derive(Default)]
struct Motion {
    previous: Vec<Row>,
    current: Vec<Row>,
    start: Option<Instant>,
}
impl Motion {
    fn update(&mut self, rows: Vec<Row>, now: Instant) -> bool {
        if self
            .current
            .iter()
            .map(|r| (&r.0, r.2))
            .eq(rows.iter().map(|r| (&r.0, r.2)))
        {
            self.current = rows;
            return false;
        }
        self.previous = std::mem::replace(&mut self.current, rows);
        self.start = Some(now);
        true
    }
    fn phase(&self, now: Instant) -> f64 {
        let t = self.start.map_or(1., |start| {
            (now.duration_since(start).as_secs_f64() / ANIMATION_SECONDS).min(1.)
        });
        t * t * (3. - 2. * t)
    }
    fn frame(&self, name: &str, val: Option<u8>, phase: f64) -> (Option<u8>, f64) {
        let old = self.previous.iter().find(|r| r.0 == name).and_then(|r| r.2);
        let start = old.unwrap_or(0) as f64;
        let level = val.map_or(0., |p| start + (p as f64 - start) * phase);
        (old.or(val), level)
    }
}
#[test]
fn transition() {
    let mut m = Motion::default();
    let rows = |p| vec![("JBL".to_owned(), String::new(), Some(p), "headphones")];
    let now = Instant::now();
    assert!(m.update(rows(45), now));
    assert!(m.update(rows(40), now));
    assert!(!m.update(rows(40), now));
    assert_eq!(
        m.frame("JBL", Some(40), m.phase(now + ANIMATION_DURATION / 2)),
        (Some(45), 42.5)
    );
    assert_eq!(m.phase(now + Duration::from_secs(1)), 1.);
}
mod settings;
mod startup;
mod window;
use icons::icon;
use settings::*;
const EXIT_APP: u32 = WM_APP + 78;
const REFRESH_WINDOW_ICON: u32 = WM_APP + 79;
const AUTO_LAYOUT_INFO: usize = 304;
const GPU_MODE_INFO: usize = 306;
struct CardPosition { from: [i32; 4], to: [i32; 4], start: Instant }
fn card_progress(start: Instant, now: Instant) -> f64 {
    let t = (now.duration_since(start).as_secs_f64() / ANIMATION_SECONDS).min(1.);
    t * t * (3. - 2. * t)
}
impl CardPosition {
    fn at(&self, now: Instant) -> [i32; 4] {
        let t = card_progress(self.start, now);
        std::array::from_fn(|i| self.from[i] + ((self.to[i] - self.from[i]) as f64 * t).round() as i32)
    }
}
struct LayoutReflow {
    start: Instant,
    from_list: f64,
}
impl LayoutReflow {
    fn amount(&self, now: Instant, list: bool) -> f64 {
        let t = card_progress(self.start, now);
        self.from_list + (u8::from(list) as f64 - self.from_list) * t
    }

    fn active(&self, now: Instant) -> bool {
        now.duration_since(self.start) < ANIMATION_DURATION
    }
}
#[test]
fn card_position_slides_and_resizes_without_snapping() {
    let start = Instant::now();
    let position = CardPosition { from: [10, 20, 200, 300], to: [40, 50, 400, 300], start };
    assert_eq!(position.at(start), position.from);
    let midway = position.at(start + ANIMATION_DURATION / 2);
    assert!(midway[0] > 10 && midway[0] < 40);
    assert!(midway[2] > 200 && midway[2] < 400);
    assert_eq!(position.at(start + ANIMATION_DURATION), position.to);
}
#[derive(Default)]
struct Ui {
    maximized: bool,
    sizing: bool,
    client_size: (i32, i32),
    card_layout: Option<(bool, i32)>,
    reflow: Option<LayoutReflow>,
    star_animation: Option<(String, Instant)>,
    scroll_target: i32,
    scroll_max: i32,
    card_positions: std::collections::HashMap<String, CardPosition>,
    lock_animation: Option<(String, Instant)>,
    devices: device_order::Preferences,
    card_hits: Vec<(RECT, usize)>,
    card_pickups: Vec<(RECT, usize, (i32, i32))>,
    device_drag: Option<DeviceDrag>,
    drop_offset: Option<(String, i32, i32)>,
    hidden: Vec<String>,
    trashing: Vec<(String, Instant)>,
    scanned: bool,
    accent_layer: Option<bool>,
    switch_anim: Option<(usize, f64, Instant)>,
    acceleration_change: Option<Instant>,
    acceleration_active: bool,
    fade: Option<Instant>,
    source: [u32; 9],
    target: Option<[u32; 9]>,
    anchor: usize,
    picker: Option<picker::Picker>,
    pressed: usize,
    pulse: usize,
    click: Option<Instant>,
    slide: Option<Instant>,
    spin: Option<Instant>,
    done: Option<f64>,
    hover_at: Option<Instant>,
    drag: bool,
    motion: Motion,
    s: Settings,
    menu: bool,
    scroll: i32,
    hits: Vec<(RECT, usize)>,
    hover: usize,
}
thread_local! {
    static UI:std::cell::RefCell<Ui>=Default::default();
    static MAIN_MOVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
unsafe fn block(d: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let b = CreateSolidBrush(c);
    let o = SelectObject(d, b);
    RoundRect(d, x, y, x + w, y + h, r, r);
    SelectObject(d, o);
    DeleteObject(b);
}
unsafe fn face(z: i32) -> *const u16 {
    let _ = z;
    windows_sys::w!("Segoe UI")
}
unsafe fn txt(d: HDC, x: i32, y: i32, w: i32, z: i32, c: u32, t: &str, mid: bool) {
    if t.is_empty() || w <= 0 {
        return;
    }
    let f = CreateFontW(
        -z,
        0,
        0,
        0,
        if z >= 17 { 700 } else { 600 },
        0,
        0,
        0,
        1,
        0,
        0,
        4,
        0,
        face(z),
    );
    let o = SelectObject(d, f);
    SetTextColor(d, c);
    let mut a: Vec<u16> = t.encode_utf16().collect();
    DrawTextW(
        d,
        a.as_mut_ptr(),
        a.len() as _,
        &mut rect(x, y, w, z + 10),
        DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | if mid { DT_CENTER } else { 0 },
    );
    SelectObject(d, o);
    DeleteObject(f);
}
fn elapsed(t: Option<Instant>) -> f64 {
    t.map_or(100., |at| at.elapsed().as_secs_f64())
}
fn ease(t: f64) -> f64 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
fn mix(a: u32, b: u32, t: f64) -> u32 {
    let mut v = 0;
    for i in [0, 8, 16] {
        let x = ((a >> i) & 255) as f64;
        let y = ((b >> i) & 255) as f64;
        v |= ((x + (y - x) * t).round() as u32) << i;
    }
    v
}
impl Ui {
    fn update_window_state(&mut self, maximized: bool) {
        if self.maximized != maximized {
            self.maximized = maximized;
            // Windows animates the window itself. Start with the new layout
            // so the cards don't animate again from the previous window size.
            self.card_layout = None;
            self.card_positions.clear();
            self.reflow = None;
        }
    }

    fn colors(&self) -> [u32; 9] {
        let target = self.target.unwrap_or_else(|| settings::active(self.s));
        let mut colors = transition::frame(self.source, target, self.phase());
        if let Some(new) = self.accent_layer {
            let endpoint = if new { target } else { self.source };
            colors[6..8].copy_from_slice(&endpoint[6..8]);
        }
        colors
    }
    fn phase(&self) -> f64 {
        (elapsed(self.fade) / ANIMATION_SECONDS).min(1.)
    }
    fn moving(&self) -> bool {
        self.device_drag.is_some()
            || self.reflow.as_ref().is_some_and(|reflow| reflow.active(Instant::now()))
            || self.star_animation.as_ref().is_some_and(|(_, at)| at.elapsed() < ANIMATION_DURATION)
            || self.card_positions.values().any(|p| p.from != p.to && p.start.elapsed() < ANIMATION_DURATION)
            || self.lock_animation.as_ref().is_some_and(|(_, at)| at.elapsed() < ANIMATION_DURATION)
            || self.motion.phase(Instant::now()) < 1.
            || self.switch_anim.is_some_and(|(_, _, at)| at.elapsed() < ANIMATION_DURATION)
            || self.acceleration_change.is_some_and(|at| at.elapsed() < ANIMATION_DURATION)
            || elapsed(self.click) < 0.18
            || elapsed(self.slide) < ANIMATION_SECONDS
            || elapsed(self.hover_at) < 0.15
            || matches!(self.hover, AUTO_LAYOUT_INFO | GPU_MODE_INFO) && elapsed(self.hover_at) < 0.45
            || self.spin.is_some()
                && self
                    .done
                    .is_none_or(|stop| elapsed(self.spin) / 0.46 < stop)
    }
    fn switch_level(&self, id: usize, on: bool) -> f64 {
        let target = on as u8 as f64;
        match self.switch_anim {
            Some((active, from, at)) if active == id => {
                from + (target - from) * ease((at.elapsed().as_secs_f64() / ANIMATION_DURATION.as_secs_f64()).min(1.))
            }
            _ => target,
        }
    }
    fn start_switch(&mut self, id: usize, on: bool) {
        self.switch_anim = Some((id, self.switch_level(id, on), Instant::now()));
    }
    fn push(&self, id: usize) -> i32 {
        if self.pressed == id {
            2
        } else if self.pulse == id {
            (2. * (1. - ease(elapsed(self.click) / 0.17))).round() as i32
        } else {
            0
        }
    }
    fn hover_color(&self, id: usize, a: u32, b: u32) -> u32 {
        if self.hover == id {
            mix(a, b, ease(elapsed(self.hover_at) / 0.12))
        } else {
            a
        }
    }
    fn open_color(&mut self, id: usize) {
        let theme = id == 70;
        let col = settings::active(self.s)[if theme { 0 } else { 6 }];
        self.anchor = id;
        self.picker = Some(picker::Picker::new(theme, col.swap_bytes() >> 8));
    }
    fn finish_picker(&mut self, code: i32) -> Option<Settings> {
        if code == 0 {
            return None;
        }
        let p = self.picker.take()?;
        self.hover = 0;
        if code < 0 {
            return None;
        }
        if p.theme {
            self.s.theme_rgb = Some(p.rgb)
        } else {
            self.s.accent_rgb = Some(p.rgb)
        }
        Some(self.s)
    }
    fn hit(&self, x: i32, y: i32) -> usize {
        self.hits
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map_or(0, |v| v.1)
    }
    fn card_at(&self, x: i32, y: i32) -> Option<usize> {
        self.card_hits.iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|(_, index)| *index)
    }

    fn drop_slot(&self, x: i32, y: i32) -> Option<usize> {
        self.card_at(x, y).or_else(|| {
            self.card_hits.iter()
                .filter_map(|(r, index)| {
                    let dx = (r.left - x).max(x - r.right).max(0);
                    let dy = (r.top - y).max(y - r.bottom).max(0);
                    (y >= 136 && dx <= 9 && dy <= 9).then_some((dx * dx + dy * dy, *index))
                })
                .min().map(|(_, index)| index)
        })
    }

    fn save_devices(&mut self, next: device_order::Preferences) -> std::io::Result<()> {
        next.save()?;
        self.devices = next;
        Ok(())
    }
    unsafe fn draw(&mut self, d: HDC, w: i32, h: i32) {
        let resized = std::mem::replace(&mut self.client_size, (w, h)) != (w, h);
        self.hits.clear();
        self.card_hits.clear();
        self.card_pickups.clear();
        let s = self.s;
        let [bg, card, raised, border, fg, muted, ac, ink, track] = self.colors();
        block(d, 0, 0, w + 2, h + 2, 0, bg);
        let width = (w - 48).max(1);
        let x = (w - width) / 2;
        let end = x + width;
        let slide = 1. - ease(elapsed(self.slide) / ANIMATION_SECONDS);
        let spin = elapsed(self.spin) / 0.46;
        if self.done.is_some_and(|stop| spin >= stop) {
            self.spin = None;
            self.done = None;
        }
        icons::badge(d, x, 18, 34, ac, bg, true);

        txt(d, x + 45, 20, 138, 21, fg, "Batterino", false);
        for (id, k) in [
            (1, if self.menu { "back" } else { "gear" }),
            (3, "refresh"),
            (7, "pin"),
        ] {
            if self.menu && id != 1 {
                continue;
            }
            let slot = match id { 1 => 0, 7 => 1, 3 => 2, _ => 0 };
            let u = end - 38 - slot * 42;
            let by = 80;
            let active = false;
            let b = if id == 7 && s.pinned { ac } else { self.hover_color(id, raised, border) };
            let q = self.push(id);
            block(d, u + q, by + q, 38 - 2 * q, 38 - 2 * q, 20, b);
            let hovered = if self.hover == id {
                ease(elapsed(self.hover_at) / 0.15)
            } else {
                0.
            };
            let angle = match id {
                1 if !self.menu => -slide * 0.68 + hovered * 0.24,
                2 => {
                    if self.pulse == 2 {
                        (1. - ease(elapsed(self.click) / 0.18)) * 0.45
                    } else {
                        0.
                    }
                }
                3 if self.spin.is_some() => spin * std::f64::consts::TAU,
                _ => 0.,
            };
            let icon_color = if id == 7 && s.pinned { ink } else if active { ink } else if id == 3 && self.spin.is_some() { ac } else { fg };
            if matches!(id, 4..=6) {
                icons::icon(d, k, u + 11 + q, by + 11 + q, 16 - 2 * q, icon_color, b);
            } else {
                icons::animated(d, k, u + 9 + q, by + 9 + q, 20 - 2 * q, icon_color, b, angle);
            }
            self.hits.push((rect(u, by, 38, 38), id));
        }
        let maximize_icon = if self.maximized { "restore" } else { "max" };
        for (slot, (id, kind)) in [(6, "exit"), (5, maximize_icon), (4, "min")].into_iter().enumerate() {
            let u = end - 38 - slot as i32 * 42;
            let q = self.push(id);
            let b = self.hover_color(id, raised, border);
            block(d, u + q, 16 + q, 38 - 2*q, 38 - 2*q, 20, b);
            icons::icon(d, kind, u + 11 + q, 27 + q, 16 - 2*q, fg, b);
            self.hits.push((rect(u, 16, 38, 38), id));
        }
        block(d, x, 68, width, 2, 0, border);
        SetWindowOrgEx(d, 0, -(slide * 30.).round() as i32, null_mut());
        if self.menu {
            // Scale the entire settings panel from its top-left corner. Keep the
            // title bar and color picker in client coordinates.
            let panel_top = 78;
            let base_height = 124 + 5 * 61 + 36 - panel_top;
            let scale = if self.maximized {
                ((h - panel_top - 28) as f32 / base_height as f32)
                    .min(width as f32 / 750.0)
                    .max(1.0)
            } else {
                1.0
            };
            let saved = SaveDC(d);
            let scale = if saved != 0 && scale > 1.0
                && SetGraphicsMode(d, GM_ADVANCED) != 0
                && SetWorldTransform(d, &XFORM {
                    eM11: scale, eM12: 0.0, eM21: 0.0, eM22: scale,
                    eDx: x as f32 * (1.0 - scale),
                    eDy: panel_top as f32 * (1.0 - scale),
                }) != 0
            {
                scale
            } else {
                1.0
            };
            let ww = if self.maximized { (width as f32 / scale).floor() as i32 } else { width.min(750) };
            let left = if self.maximized { x } else { (w - ww) / 2 };
            let logical_height = panel_top + ((h - panel_top) as f32 / scale).floor() as i32;
            let reset_width = 58;
            let right_inset = (48.0 / scale).ceil() as i32;
            let reset_edge = if self.maximized { left + ww - right_inset } else { (left + ww).min(end - 48) };
            let reset_x = reset_edge - reset_width;
            let first_panel_hit = self.hits.len();
            txt(d, left, 81, 160, 26, fg, "Customize", false);
            if !self.hidden.is_empty() {
                let button_width = if ww < 460 { 94 } else { 126 };
                let button_x = reset_x - button_width - 8;
                let color = self.hover_color(RESTORE_DEVICES, raised, border);
                block(d, button_x, 81, button_width, 30, 12, color);
                txt(d, button_x, 87, button_width, 14, fg,
                    if ww < 460 { "Restore" } else { "Restore devices" }, true);
                self.hits.push((rect(button_x, 81, button_width, 30), RESTORE_DEVICES));
            }
            txt(
                d,
                reset_x,
                88 + self.push(90),
                reset_width,
                15,
                ac,
                "Reset",
                true,
            );
            self.hits.push((rect(reset_x, 78, reset_width, 36), 90));
            let groups: [(&str, &[&str], usize); 4] = [
                ("Theme", &THEMES, s.theme),
                (
                    "Accent",
                    &["Green", "Blue", "Purple", "Orange", "Pink", "Red"],
                    s.accent,
                ),
                ("Layout", &["Auto", "Cards", "List"], s.layout),
                ("Meter", &["Ring", "Ticks", "Bar"], s.style),
            ];
            let off = if ww < 510 { 69 } else { 105 };
            let dy = if scale > 1.0 { 61 } else { ((logical_height - 148) / 6).clamp(39, 61) };
            let switches = [
                (60, "Compact mode", s.compact), (61, "Hide status", s.hide),
                (62, "Tray icon", s.tray), (300, "Close to tray", s.close_to_tray),
                (302, "Start at login", s.startup), (303, "GPU mode", s.gpu),
            ];
            let cell = (ww - off) / 3;
            let track_width = if cell < 135 { 32 } else { 46 };
            txt(d, left, 133 + 4 * dy, off, 15, muted, "Display", false);
            txt(d, left, 133 + 5 * dy, off, 15, muted, "Behavior", false);
            for (index, (id, label, on)) in switches.into_iter().enumerate() {
                    let y = 124 + (4 + index as i32 / 3) * dy;
                    let start = left + off + index as i32 % 3 * cell;
                    let card_width = cell - 4;
                    let u = start + card_width - track_width - 5;
                    let level = self.switch_level(id, on);
                    let label_x = start + 6;
                    let label_width = u - label_x - 4 - if id == 303 { 17 } else { 0 };
                    let font_size = if label_width < 75 { 11 } else if label_width < 110 { 13 } else { 15 };
                    let card_color = self.hover_color(id, card, raised);
                    block(d, start, y, card_width, 36, 12, border);
                    block(d, start + 1, y + 1, card_width - 2, 34, 11, card_color);
                    let lines = match id {
                        60 if label_width < 76 => Some(("Compact", "mode")),
                        300 if label_width < 70 => Some(("Close to", "tray")),
                        302 if label_width < 70 => Some(("Start at", "login")),
                        303 if label_width < 48 => Some(("GPU", "mode")),
                        _ => None,
                    };
                    if let Some((first, second)) = lines {
                        let size = font_size.min(13);
                        let line_height = size + 1;
                        let top = y + (36 - 2 * line_height) / 2 - 3;
                        txt(d, label_x, top, label_width, size, fg, first, false);
                        txt(d, label_x, top + line_height, label_width, size, fg, second, false);
                    } else {
                        txt(d, label_x, y + (36 - font_size) / 2 - 1, label_width, font_size, fg, label, false);
                    }
                    let track_color = mix(raised, ac, level);
                    block(d, u, y + 5, track_width, 26, 26, if self.hover == id { ac } else { border });
                    block(d, u + 1, y + 6, track_width - 2, 24, 24, track_color);
                    let knob_x = u + 4 + ((track_width - 26) as f64 * level).round() as i32;
                    block(d, knob_x, y + 9, 18, 18, 18, mix(muted, ink, level));
                    if id == 303 {
                        let x = label_x + label_width.min(font_size * 5);
                        let top = y + 12;
                        let outline = self.hover_color(GPU_MODE_INFO, mix(card_color, fg, 0.65), fg);
                        icon(d, "info", x, top, 16, outline, card_color);
                        self.hits.push((rect(x - 1, top - 3, 18, 22), GPU_MODE_INFO));
                    }
                    self.hits.push((rect(start, y, card_width, 36), id));
            }
            for (i, (title, opts, val)) in groups.iter().enumerate() {
                let y = 124 + i as i32 * dy;
                txt(d, left, y + 9, off, 15, muted, title, false);
                let custom = if i < 2 {
                    if ww < 550 {
                        60
                    } else {
                        80
                    }
                } else {
                    0
                };
                let step = (ww - off - custom) / opts.len() as i32;
                if i < 2 {
                    let id = 70 + i;
                    let u = left + ww - custom;
                    let q = self.push(id);
                    let on = if i == 0 {
                        s.theme_rgb.is_some()
                    } else {
                        s.accent_rgb.is_some()
                    };
                    let b = if on {
                        settings::swatch(if i == 0 { s.theme_rgb.unwrap_or(0) } else { s.accent_rgb.unwrap_or(0) }).0
                    } else {
                        self.hover_color(id, raised, border)
                    };
                    block(
                        d,
                        u + q,
                        y + q,
                        custom - 4 - 2 * q,
                        36 - 2 * q,
                        16,
                        if on || (self.picker.is_some() && self.anchor == id) {
                            fg
                        } else {
                            b
                        },
                    );
                    block(
                        d,
                        u + 2 + q,
                        y + 2 + q,
                        custom - 8 - 2 * q,
                        32 - 2 * q,
                        14,
                        b,
                    );
                    let font_size = if ww < 550 { 13 } else { 14 };
                    txt(d, u, y + 7 + q, custom - 4, font_size, fg, "Custom", true);
                    self.hits.push((rect(u, y, custom - 4, 36), id));
                }
                for slot in 0..opts.len() {
                    let j = if i == 0 { order::ORDER[slot] } else { slot };
                    let label = opts[j];
                    let id = 10 + i * 10 + j;
                    let u = left + off + step * slot as i32;
                    let y = y + self.push(id);
                    let on = j == *val
                            && !(i == 0 && s.theme_rgb.is_some()
                                || i == 1 && s.accent_rgb.is_some());
                    let base = self.hover_color(id, raised, border);
                    let (b, tc) = if i == 1 {
                        let palette = settings::active(Settings {
                            accent: j,
                            accent_rgb: None,
                            ..s
                        });
                        (palette[6], palette[7])
                    } else if i == 0 {
                        let p = palette(j, s.accent);
                        (p[1], p[4])
                    } else if on {
                        (ac, ink)
                    } else {
                        (base, fg)
                    };
                    if i < 2 {
                        block(
                            d,
                            u,
                            y,
                            step - 4,
                            36,
                            16,
                            if on {
                                fg
                            } else if self.hover == id {
                                ac
                            } else {
                                border
                            },
                        );
                        block(d, u + 2, y + 2, step - 8, 32, 14, b);
                    } else {
                        block(d, u, y, step - 4, 36, 16, b);
                    }
                    let check = on && i < 2 && step >= 86;
                    if check {
                        icon(d, "check", u + 8, y + 11, 14, tc, b);
                    }
                    let z = if step < 45 {
                        9
                    } else if step < 58 {
                        10
                    } else if step < 76 {
                        12
                    } else {
                        14
                    };
                    let pad = if check { 13 } else { 0 };
                    let info_space = if id == 30 { 22 } else { 0 };
                    if id == 30 {
                        let x = u + (step - 4 - info_space) / 2 + 22;
                        let top = y + 10;
                        let outline = self.hover_color(AUTO_LAYOUT_INFO, mix(b, tc, 0.65), tc);
                        icon(d, "info", x, top, 16, outline, b);
                        self.hits.push((rect(x - 2, top - 3, 20, 22), AUTO_LAYOUT_INFO));
                    }
                    txt(
                        d,
                        u + pad,
                        y + (34 - z) / 2 - 2,
                        step - 4 - pad - info_space,
                        z,
                        tc,
                        label,
                        true,
                    );
                    self.hits.push((rect(u, y, step - 4, 36), id));
                }
            }
            if matches!(self.hover, AUTO_LAYOUT_INFO | GPU_MODE_INFO)
                && elapsed(self.hover_at) >= 0.40 && self.picker.is_none() {
                if let Some((r, _)) = self.hits.iter().find(|(_, id)| *id == self.hover) {
                    let tw = 350.min(ww);
                    let tx = r.left.clamp(left, left + ww - tw);
                    let ty = (r.bottom + 5).min(logical_height - 34);
                    block(d, tx, ty, tw, 32, 12, border);
                    block(d, tx + 1, ty + 1, tw - 2, 30, 11, raised);
                    let tip = if self.hover == GPU_MODE_INFO {
                        "Uses your GPU to scale and display the app."
                    } else {
                        "Auto uses a list in narrow windows or Compact mode."
                    };
                    txt(d, tx + 10, ty + 7, tw - 20, 14, fg, tip, false);
                }
            }
            if saved != 0 { RestoreDC(d, saved); }
            let scale_y = |y: i32| panel_top + ((y - panel_top) as f32 * scale).round() as i32;
            if scale > 1.0 {
                let scale_x = |u: i32| x + ((u - x) as f32 * scale).round() as i32;
                for (bounds, _) in &mut self.hits[first_panel_hit..] {
                    bounds.left = scale_x(bounds.left);
                    bounds.right = scale_x(bounds.right);
                    bounds.top = scale_y(bounds.top);
                    bounds.bottom = scale_y(bounds.bottom);
                }
            }
            if let Some(p) = self.picker.as_mut() {
                if let Some((r, _)) = self.hits.iter().find(|(_, id)| *id == self.anchor) {
                    SetWindowOrgEx(d, 0, 0, null_mut());
                    p.draw(
                        d,
                        w,
                        h,
                        (r.left + r.right) / 2,
                        scale_y(168 + dy),
                        [bg, card, raised, border, fg, muted, ac, ink, track],
                    );
                }
            }
            return;
        }
        let phase = self.motion.phase(Instant::now());
        let data = &self.motion.current;
        txt(d, x, 83, 145, 30, fg, "Devices", false);
        block(d, x + 122, 92, 32, 25, 22, raised);
        txt(d, x + 122, 94, 32, 15, ac, &data.len().to_string(), true);
        if data.is_empty() {
            self.scroll_max = 0;
            self.scroll_target = 0;
            self.card_layout = None;
            self.reflow = None;
            self.card_positions.clear();
            let message = if !self.scanned { "Checking devices..." }
                else if self.hidden.is_empty() { "No battery readings available" }
                else { "Restore devices in Settings" };
            txt(d, x, 159, width, 18, muted, message, true);
            return;
        }
        let list = s.layout == 2 || (s.layout == 0 && (width < 570 || s.compact));
        let cols = if list {
            1
        } else {
            (width / 278).clamp(1, 3).min(data.len() as i32)
        };
        let now = Instant::now();
        let layout = (list, cols);
        if let Some(previous) = self.card_layout.replace(layout) {
            if previous != layout || (resized && !self.sizing) {
                let from_list = self.reflow.as_ref().map_or(u8::from(previous.0) as f64,
                    |reflow| reflow.amount(now, previous.0));
                self.reflow = Some(LayoutReflow { start: now, from_list });
                pacing::wake();
            }
        }
        let reflow = self.reflow.as_ref().filter(|reflow| reflow.active(now));
        let list_amount = reflow.map_or(u8::from(list) as f64, |reflow| reflow.amount(now, list));
        let slide = |card: i32, row: i32| card + ((row - card) as f64 * list_amount).round() as i32;
        let gap = 16;
        let cw = (width + gap) / cols - gap;
        let room = h - 161;
        let ch = if list {
            if s.compact {
                95
            } else {
                (room / 2 - 8).clamp(112, 164)
            }
        } else if s.compact {
            240
        } else {
            (room - 16).max(266)
        };
        let nr = (data.len() as i32 + cols - 1) / cols;
        let max = (nr * (ch + gap) - gap - room).max(0);
        self.scroll = self.scroll.clamp(0, max);
        self.scroll_max = max;
        self.scroll_target = self.scroll_target.clamp(0, max);
        let save = SaveDC(d);
        IntersectClipRect(d, 0, 136, w, h);
        let first = (self.scroll / (ch + gap)) as usize * cols as usize;
        let last = (((self.scroll + (h - 136).max(0)) / (ch + gap) + 1) * cols) as usize;
        for i in first.min(data.len())..last.min(data.len()) {
            let slot_x = x + i as i32 % cols * (cw + gap);
            let slot_y = 138 + i as i32 / cols * (ch + gap) - self.scroll;
            let top = slot_y.max(136);
            if top < (slot_y + ch).min(h) {
                self.card_hits.push((rect(slot_x, top, cw, (slot_y + ch).min(h) - top), i));
            }
        }
        let drag = self.device_drag.as_ref();
        let held = drag.and_then(|drag| data.iter().position(|row| row.0 == drag.name));
        let target = drag.and_then(|drag| self.drop_slot(drag.pointer.0, drag.pointer.1))
            .filter(|&i| !self.devices.locked.contains(&data[i].0));
        let preview = held.zip(target).and_then(|(from, to)| {
            let mut order = self.devices.clone();
            if !order.move_device(data, &data[from].0, &data[to].0) { return None; }
            let mut arranged = data.clone();
            order.arrange(&mut arranged);
            Some(arranged)
        });

        for i in (0..data.len()).filter(|i| Some(*i) != held).chain(held) {
            let (name, msg, val, kind) = &data[i];
            let locked = self.devices.locked.contains(name);
            let slot_x = x + i as i32 % cols * (cw + gap);
            let slot_y = 138 + i as i32 / cols * (ch + gap) - self.scroll;
            let mut destination = [slot_x, slot_y + self.scroll, cw, ch];
            if Some(i) == held {
                let drag = drag.unwrap();
                destination[0] += drag.pointer.0 - drag.origin.0 + drag.pickup_offset.0;
                destination[1] += drag.pointer.1 - drag.origin.1 + self.scroll - drag.scroll + drag.pickup_offset.1;
            } else if let Some(slot) = preview.as_ref().and_then(|rows| rows.iter().position(|row| &row.0 == name)) {
                destination[0] = x + slot as i32 % cols * (cw + gap);
                destination[1] = 138 + slot as i32 / cols * (ch + gap);
            }
            if reflow.is_none() && drag.is_none() && !resized && (slot_y >= h || slot_y + ch <= 136)
                && !self.card_positions.contains_key(name) { continue; }
            if !self.card_positions.contains_key(name) {
                self.card_positions.insert(name.clone(), CardPosition { from: destination, to: destination, start: now });
            }
            let position = self.card_positions.get_mut(name).unwrap();
            if Some(i) == held || (resized && reflow.is_none()) {
                *position = CardPosition { from: destination, to: destination, start: now };
            } else if let Some(reflow) = reflow {
                if position.start != reflow.start {
                    *position = CardPosition { from: position.at(reflow.start), to: destination, start: reflow.start };
                } else {
                    position.to = destination;
                }
            } else if position.to != destination {
                if self.reflow.as_ref().is_some_and(|reflow| position.start == reflow.start) {
                    *position = CardPosition { from: destination, to: destination, start: now };
                } else {
                    *position = CardPosition { from: position.at(now), to: destination, start: now };
                }
            }
            let [mut u, mut y, cw, ch] = position.at(now);
            y -= self.scroll;
            if let Some(drag) = drag.filter(|_| !locked && Some(i) != held) {
                let beat = drag.start.elapsed().as_secs_f64() * 15. + i as f64 * 2.4;
                u += (beat.sin() * 2.).round() as i32;
                y += ((beat * 0.9).cos() * 1.2).round() as i32;
            }
            let latch = self.lock_animation.as_ref().filter(|(device, at)| device == name && at.elapsed() < ANIMATION_DURATION)
                .map(|(_, at)| (at.elapsed().as_secs_f64() / ANIMATION_DURATION.as_secs_f64()).clamp(0., 1.));
            if let Some(t) = latch { y -= (3. * (std::f64::consts::PI * t).sin()).round() as i32; }
            if y >= h || y + ch <= 136 {
                continue;
            }
            if drag.is_none() {
                let top = y.max(136);
                self.card_pickups.push((rect(u, top, cw, (y + ch).min(h) - top), i, (u - slot_x, y - slot_y)));
            }
            let c = if val.is_some() { ac } else { muted };

            let action_x = u + cw - slide(10, 112);
            let action_y = y + slide(10, ch / 2 - 18);
            let trash_center = (action_x - 53, action_y + 18);
            let trash_phase = self.trashing.iter().find(|(device, _)| device == name)
                .map(|(_, start)| (now.saturating_duration_since(*start).as_secs_f64() / ANIMATION_SECONDS).min(1.));
            let mut transform = None;
            if let Some(t) = trash_phase {
                if t >= 0.66 {
                    trash_pixels(d, trash_center, (t - 0.66) / 0.34, bg, ac);
                    continue;
                }
                let progress = t / 0.66;
                let shrink = progress * progress * (3. - 2. * progress);
                let scale = (1. - shrink * 0.98) as f32;
                let (px, py) = (trash_center.0 as f32, trash_center.1 as f32);
                transform = Some(SaveDC(d));
                SetGraphicsMode(d, GM_ADVANCED);
                SetWorldTransform(d, &XFORM {
                    eM11: scale, eM12: 0., eM21: 0., eM22: scale,
                    eDx: px * (1. - scale), eDy: py * (1. - scale),
                });
            }
            let outline = if Some(i) == held || (!locked && target == Some(i)) { ac }
                else if trash_phase.is_some() { mix(border, ac, 0.48) } else { border };
            block(d, u, y, cw, ch, 36, outline);
            block(d, u + 1, y + 1, cw - 2, ch - 2, 35, card);
            let star_id = FAVORITE_DEVICE + i;
            let hide_id = HIDE_DEVICE + i;
            let interactive = trash_phase.is_none() && drag.is_none() && action_y >= 136;
            let mut action_left = action_x;
            if s.tray {
            let selected = s.favorite == i;
            let star_phase = self.star_animation.as_ref()
                .filter(|(device, at)| device == name && at.elapsed() < ANIMATION_DURATION)
                .map(|(_, at)| at.elapsed().as_secs_f64() / ANIMATION_DURATION.as_secs_f64());
            let pop = star_phase.map_or(0, |t| {
                let pulse = (std::f64::consts::PI * t).sin() * (1. - t);
                (pulse * if selected { 14. } else { -9. }).round() as i32
            });
            let star_q = self.push(star_id);
            let size = 22 - 2 * star_q + pop;
            let star_side = (size * 28 + 11) / 22;
            icon(d, if selected { "star" } else { "star-outline" },
                action_x - 17 - star_side / 2, action_y + 17 - star_side / 2, star_side,
                if selected { ac } else { self.hover_color(star_id, muted, ac) }, card);
            if let Some(t) = star_phase.filter(|_| selected) {
                let radius = 8. + 10. * ease(t);
                for spark in 0..5 {
                    let angle = spark as f64 * std::f64::consts::TAU / 5. - 1.57;
                    let x = action_x - 17 + (angle.cos() * radius).round() as i32;
                    let y = action_y + 17 + (angle.sin() * radius).round() as i32;
                    let dot = (3. * (1. - t)).ceil() as i32;
                    block(d, x, y, dot, dot, 2, mix(ac, card, t));
                }
            }
            if interactive {
                self.hits.push((rect(action_x - 35, action_y, 35, 36), star_id));
            }
                action_left -= 35;
            }
            if locked || latch.is_some() {
                let opening = latch.map_or(0., |t| if locked { 1. - ease(t) } else { ease(t) });
                icon(d, "lock-shackle", action_left - 26 + (3. * opening).round() as i32,
                    action_y + 9 - (3. * opening).round() as i32, 18, ac, card);
                icon(d, "lock-body", action_left - 26, action_y + 9, 18, ac, card);
                if interactive && locked {
                    self.hits.push((rect(action_left - 34, action_y, 34, 36), UNLOCK_DEVICE + i));
                }
                action_left -= 34;
            }
            let trash_color = self.hover_color(hide_id, muted, 0x4848ed);
            icon(d, "trash", action_left - 26, action_y + 9 + self.push(hide_id), 18, trash_color, card);
            if interactive {
                self.hits.push((rect(action_left - 34, action_y, 34, 36), hide_id));
            }
            action_left -= 34;
            let ix = u + 19;
            let iy = y + slide(18, ch / 2 - 23);
            block(d, ix, iy, 46, 46, 24, raised);
            icon(d, kind, ix + 8, iy + 8, 30, c, raised);
            let nx = ix + 59;
            txt(
                d,
                nx,
                iy + if s.hide { 9 } else { 0 },
                (action_left - 5 - nx).max(0),
                if cw < 315 { 17 } else { 20 },
                fg,
                name,
                false,
            );
            if !s.hide {
                txt(
                    d,
                    nx,
                    iy + 26,
                    (action_left - 5 - nx).max(0),
                    14,
                    if msg == "Charging" { c } else { muted },
                    msg,
                    false,
                )
            }
            let cx = u + slide(cw / 2, cw - 61);
            let cy = y + ch / 2 + slide(29, 0);
            let card_radius = ((ch - 117) / 2).min(cw / 2 - 34).max(2);
            let r = slide(card_radius, (ch / 2 - 15).clamp(2, 45));
            let (from, p) = self.motion.frame(name, *val, phase);
            if s.style != 2 {
                meter::ring(d, cx, cy, r, p, c, track, s.style, card)
            }
            let z = slide((card_radius * 52 / 100).clamp(31, 83), 20);
            digits::number(
                d,
                cx,
                cy - if s.style == 2 { 11 } else { 0 },
                r,
                z,
                fg,
                from,
                *val,
                phase,
            );
            if s.style == 2 {
                let bw = slide(cw - 70, 75);
                let by = cy + slide(z / 2 + 8, 12);
                block(d, cx - bw / 2, by, bw, 10, 10, track);
                block(
                    d,
                    cx - bw / 2,
                    by,
                    meter::bar_width(bw, p),
                    10,
                    10,
                    c,
                )
            }
            if let Some(saved) = transform {
                RestoreDC(d, saved);
            }
        }
        RestoreDC(d, save);
        if self.reflow.as_ref().is_some_and(|reflow| !reflow.active(now)) {
            self.reflow = None;
        }
    }
}
unsafe fn trash_pixels(d: HDC, center: (i32, i32), progress: f64, bg: u32, accent: u32) {
    let distance = ease(progress);
    for i in 0..10 {
        let angle = i as f64 * std::f64::consts::TAU / 10. + progress * 0.36;
        let radius = distance * (16 + i % 4 * 5) as f64;
        let x = center.0 + (angle.cos() * radius).round() as i32;
        let y = center.1 + (angle.sin() * radius + 9. * progress * progress).round() as i32;
        let size = ((3 + i % 3) as f64 * (1. - progress)).ceil() as i32;
        if size > 0 {
            block(d, x - size / 2, y - size / 2, size, size, 2, mix(accent, bg, progress));
        }
    }
}
unsafe fn apply(h: HWND, s: Settings) {
    SetWindowPos(h, if s.pinned { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    let colors = settings::active(s);
    appicon::refresh(h, colors[6], colors[0]);
    let transition = UI.with(|v| {
        let mut a = v.borrow_mut();
        let changed = a.target.is_some() && a.target != Some(colors);
        if changed {
            a.source = a.colors();
            a.fade = Some(Instant::now());
        }
        a.target = Some(colors);
        changed
    });
    if transition || UI.with(|v| v.borrow().phase() < 1.) {
        pacing::wake();
    } else {
        window::title(h, !settings::light(s), colors[0]);
        appicon::update(h, colors[6], colors[0]);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    static TASKBAR_BUTTON_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    if m >= 0xc000 && m == *TASKBAR_BUTTON_CREATED.get_or_init(|| RegisterWindowMessageW(windows_sys::w!("TaskbarButtonCreated"))) {
        PostMessageW(h, REFRESH_WINDOW_ICON, 0, 0);
        return 0;
    }
    static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    if m >= 0xc000 && m == *TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"))) {
        tray::remove(h);
        PostMessageW(h, WM_APP, 0, 0);
        PostMessageW(h, REFRESH_WINDOW_ICON, 0, 0);
        return 0;
    }
    if let Some(result) = window::chrome(h, m, w, l) {
        return result;
    }
    match m {
        WM_CREATE => {
            TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(windows_sys::w!("TaskbarCreated")));
            pacing::refresh_display(h);
            pacing::start(h as usize);
            let first_run = !settings::exists() || settings::needs_background_defaults();
            let save_defaults = first_run || settings::needs_palette_defaults();
            let mut s = settings::load();
            if first_run {
                if s.startup && startup::set(true).is_err() { s.startup = false; }
            }
            if save_defaults { settings::save(s); }
            UI.with(|v| {
                let mut ui = v.borrow_mut();
                ui.s = s;
                ui.hidden = settings::hidden_devices();
                ui.devices = device_order::Preferences::load();
                ui.s.favorite = usize::MAX;
            });
            apply(h, s)
        }
        WM_ENTERSIZEMOVE => {
            UI.with(|v| v.borrow_mut().sizing = true);
        }
        WM_SIZE => {
            if w != SIZE_MINIMIZED as usize {
                UI.with(|v| v.borrow_mut().update_window_state(w == SIZE_MAXIMIZED as usize));
                InvalidateRect(h, null(), 0);
            }
            return DefWindowProcW(h, m, w, l);
        }
        WM_EXITSIZEMOVE => {
            UI.with(|v| v.borrow_mut().sizing = false);
            surface::finish_resize();
            pacing::refresh_display(h);
            InvalidateRect(h, null(), 0);
        }
        WM_DISPLAYCHANGE | WM_MOVE => {
            if m == WM_MOVE && UI.with(|v| v.borrow().sizing) {
                return DefWindowProcW(h, m, w, l);
            }
            pacing::refresh_display(h);
            return DefWindowProcW(h, m, w, l);
        }
        WM_GETMINMAXINFO => window::minimum(l),
        MOUSE_LEAVE => {
            UI.with(|v| v.borrow_mut().hover = 0);
            InvalidateRect(h, null(), 0);
        }
        EXIT_APP => { DestroyWindow(h); }
        WM_CLOSE => {
            let to_tray = UI.with(|v| { let s = v.borrow().s; s.close_to_tray && s.tray });
            if to_tray { ShowWindow(h, SW_HIDE); } else { DestroyWindow(h); }
        }
        WM_DESTROY => {
            popup::close();
            tray::remove(h);
            PostQuitMessage(0)
        }
        WM_DEVICECHANGE => {
            request_refresh();
            return 1;
        }
        WM_ERASEBKGND => return 1,
        WM_GETICON if matches!(w as u32, ICON_SMALL | ICON_SMALL2 | ICON_BIG) => {
            return appicon::window_icon(h, w as u32).unwrap_or_else(|| DefWindowProcW(h, m, w, l));
        }
        WM_SHOWWINDOW if w != 0 => {
            PostMessageW(h, REFRESH_WINDOW_ICON, 0, 0);
            return DefWindowProcW(h, m, w, l);
        }
        REFRESH_WINDOW_ICON => {
            let colors = UI.with(|v| settings::active(v.borrow().s));
            appicon::refresh(h, colors[6], colors[0]);
        }
        WM_TIMER if w == DEVICE_DRAG_TIMER => {
            if UI.with(|v| v.borrow().device_drag.is_none()) {
                KillTimer(h, DEVICE_DRAG_TIMER);
                return 0;
            }
            let mut cursor = POINT::default();
            if GetCursorPos(&mut cursor) != 0 && ScreenToClient(h, &mut cursor) != 0 {
                let scale = window::scale();
                let point = ((cursor.x as f64 / scale) as i32, (cursor.y as f64 / scale) as i32);
                UI.with(|v| {
                    if let Some(drag) = v.borrow_mut().device_drag.as_mut() {
                        drag.pointer = point;
                    }
                });
            }
            InvalidateRect(h, null(), 0);
            UpdateWindow(h);
        }
        pacing::FRAME => {
            pacing::consumed();
            popup::frame();
            let (more, scrolling, update, trash_pending, trash_finished) = UI.with(|v| {
                let mut a = v.borrow_mut();
                let scrolling = a.scroll != a.scroll_target;
                a.scroll = scroll_step(a.scroll, a.scroll_target);
                if a.motion.phase(Instant::now()) >= 1. { a.drop_offset = None; }
                let before = a.trashing.len();
                a.trashing.retain(|(_, at)| at.elapsed() < ANIMATION_DURATION);
                let finished = a.trashing.len() != before;
                let done = a.phase() >= 1.;
                let update = a.fade.map(|_| {
                    (
                        a.colors(),
                        settings::light(a.s),
                        a.target.is_some_and(|p| p[0] != a.source[0]),
                    )
                });
                if done {
                    a.fade = None;
                }
                let trash_pending = !a.trashing.is_empty();
                (a.moving() || !done || trash_pending, scrolling, update, trash_pending, finished)
            });
            if trash_finished {
                SendMessageW(h, WM_APP, 0, 0);
            }
            let device_drag = UI.with(|v| v.borrow().device_drag.is_some());
            let keep_animating = !device_drag && (trash_pending || popup::animating()
                || (more || scrolling) && (update.is_some() || IsIconic(h) == 0 || popup::visible() || UI.with(|v| v.borrow().s.tray)));
            let main_frame = more || update.is_some();
            let was_moving = MAIN_MOVING.with(|v| v.replace(main_frame));
            let shared_frame = main_frame || was_moving;
            let redraw_main = scrolling || shared_frame;
            if shared_frame { popup::refresh(); }
            if let Some((colors, light, background_changed)) = update {
                if background_changed {
                    window::title(h, !light, colors[0]);
                }
                // Taskbar colors are published immediately by apply().
            }
            if shared_frame {
                let (enabled, favorite, style, colors) = UI.with(|v| {
                    let a = v.borrow();
                    (a.s.tray, a.s.favorite, a.s.style, a.colors())
                });
                if enabled {
                    let rows = DATA.lock().unwrap().clone();
                    tray::update(h, enabled, favorite, style, colors, &rows);
                }
            }
            if redraw_main && IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
                InvalidateRect(h, null(), 0);
                UpdateWindow(h);
            }
            if keep_animating { pacing::wake(); }
        }
        WM_TIMER if w == 5 => {
            KillTimer(h, 5);
            surface::release();
        }
        tray::CALLBACK if l as u32 == WM_RBUTTONUP => {
            popup::show(h, true);
        }
        tray::CALLBACK if l as u32 == WM_LBUTTONUP => {
            if UI.with(|v| v.borrow().s.favorite != usize::MAX) {
                popup::show(h, false);
            }
        }
        WM_APP => {
            // Defer row changes during capture, but never lose refresh completion.
            if UI.with(|v| {
                let mut a = v.borrow_mut();
                if w == 1 && a.spin.is_some() {
                    a.done = Some((elapsed(a.spin) / 0.46).ceil().max(1.));
                }
                a.device_drag.is_some()
            }) { return 0; }
            let mut rows = DISCOVERED.lock().unwrap().clone();
            let lost_favorite = UI.with(|v| {
                let mut ui = v.borrow_mut();
                ui.scanned = true;
                rows.retain(|row| !ui.hidden.contains(&row.0)
                    || ui.trashing.iter().any(|(name, _)| name == &row.0));
                ui.devices.arrange(&mut rows);
                if !rows.iter().map(|r| &r.0).eq(ui.motion.current.iter().map(|r| &r.0)) {
                    let names: std::collections::HashSet<_> = rows.iter().map(|r| &r.0).collect();
                    ui.card_positions.retain(|name, _| names.contains(name));
                }
                let old_favorite = ui.s.favorite;
                ui.s.favorite = ui.devices.favorite.as_ref()
                    .and_then(|name| rows.iter().position(|row| &row.0 == name && !ui.hidden.contains(name)))
                    .unwrap_or(usize::MAX);
                old_favorite != usize::MAX && ui.s.favorite == usize::MAX
            });
            if lost_favorite { popup::close(); }
            *DATA.lock().unwrap() = Arc::new(rows.clone());
            popup::refresh();
            let (enabled, favorite) = UI.with(|v| {
                let a = v.borrow();
                (a.s.tray, a.s.favorite)
            });
            let (style, colors) = UI.with(|v| {
                let a = v.borrow();
                (a.s.style, a.colors())
            });
            tray::update(h, enabled, favorite, style, colors, &rows);
            if UI.with(|v| {
                let mut a = v.borrow_mut();
                a.motion.update(rows, Instant::now()) || a.moving()
            }) {
                pacing::wake();
            }
            InvalidateRect(h, null(), 0);
        }
        WM_MOUSEWHEEL => {
            UI.with(|v| {
                let mut a = v.borrow_mut();
                if !a.menu {
                    a.scroll_target = (a.scroll_target - (w as i32 >> 16) / 2).clamp(0, a.scroll_max);
                }
            });
            pacing::wake();
        }
        WM_CHAR if UI.with(|v| v.borrow().picker.is_some()) => {
            let saved = UI.with(|v| {
                let mut a = v.borrow_mut();
                let code = a.picker.as_mut().unwrap().key(w as u32);
                a.finish_picker(code)
            });
            if let Some(s) = saved {
                apply(h, s);
                settings::save(s)
            }
            pacing::wake();
            InvalidateRect(h, null(), 0);
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            let picker_was_dragging = UI.with(|v| {
                let mut ui = v.borrow_mut();
                if !std::mem::take(&mut ui.drag) { return false; }
                if let Some(picker) = ui.picker.as_mut() { picker.cancel_pointer(); }
                true
            });
            if picker_was_dragging {
                if m == WM_CANCELMODE { ReleaseCapture(); }
                InvalidateRect(h, null(), 0);
            }
            if UI.with(|v| v.borrow_mut().device_drag.take().is_some()) {
                KillTimer(h, DEVICE_DRAG_TIMER);
                if m == WM_CANCELMODE { ReleaseCapture(); }
                SendMessageW(h, WM_APP, 0, 0);
                pacing::wake();
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE | WM_KEYDOWN => {
            let scale = window::scale();
            let x = (l as i16 as f64 / scale) as i32;
            let y = ((l >> 16) as i16 as f64 / scale) as i32;
            let (id, editing, drag) = UI.with(|v| {
                let a = v.borrow();
                (a.hit(x, y), a.picker.is_some(), a.drag)
            });
            if m == WM_MOUSEMOVE && UI.with(|v| {
                let mut ui = v.borrow_mut();
                if let Some(drag) = ui.device_drag.as_mut() {
                    drag.pointer = (x, y);
                    return true;
                }
                false
            }) {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                InvalidateRect(h, null(), 0);
                return 0;
            }
            if m == WM_LBUTTONUP && UI.with(|v| v.borrow().device_drag.is_some()) {
                let saved: std::io::Result<()> = UI.with(|v| {
                    let mut ui = v.borrow_mut();
                    let drag = ui.device_drag.take().unwrap();
                    let mut next = ui.devices.clone();
                    let dx = x - drag.origin.0 + drag.pickup_offset.0;
                    let dy = y - drag.origin.1 + ui.scroll - drag.scroll + drag.pickup_offset.1;
                    if let Some(row) = ui.drop_slot(x, y).and_then(|i| ui.motion.current.get(i)) {
                        if next.move_device(&ui.motion.current, &drag.name, &row.0) {
                            ui.save_devices(next)?;
                        }
                    }
                    if dx != 0 || dy != 0 {
                        ui.drop_offset = Some((drag.name, dx, dy));
                        ui.motion.previous = ui.motion.current.clone();
                        ui.motion.start = Some(Instant::now());
                    }
                    Ok(())
                });
                KillTimer(h, DEVICE_DRAG_TIMER);
                ReleaseCapture();
                if saved.is_err() { device_save_error(h); }
                SendMessageW(h, WM_APP, 0, 0);
                return 0;
            }
            if m == WM_KEYDOWN && w == 27 && UI.with(|v| v.borrow_mut().device_drag.take().is_some()) {
                KillTimer(h, DEVICE_DRAG_TIMER);
                ReleaseCapture();
                SendMessageW(h, WM_APP, 0, 0);
                pacing::wake();
                return 0;
            }
            if m == WM_RBUTTONUP && UI.with(|v| v.borrow().device_drag.is_some()) {
                return 0;
            }
            if m == WM_RBUTTONUP || m == WM_LBUTTONUP && id >= FAVORITE_DEVICE {
                let changed = UI.with(|v| {
                    let mut ui = v.borrow_mut();
                    let index = if m == WM_RBUTTONUP {
                        ui.card_at(x, y)
                    } else if ui.pressed != id {
                        None
                    } else if id >= UNLOCK_DEVICE {
                        Some(id - UNLOCK_DEVICE)
                    } else if ui.s.tray {
                        Some(id - FAVORITE_DEVICE)
                    } else {
                        None
                    };
                    ui.pressed = 0;
                    let Some(name) = index.and_then(|i| ui.motion.current.get(i)).map(|row| row.0.clone()) else {
                        return Ok(false);
                    };
                    if ui.hidden.contains(&name) { return Ok(false); }
                    let mut next = ui.devices.clone();
                    let mut latch = None;
                    let star = (m != WM_RBUTTONUP && id < UNLOCK_DEVICE).then(|| name.clone());
                    if m == WM_RBUTTONUP || id >= UNLOCK_DEVICE {
                        latch = Some(name.clone());
                        if next.locked.contains(&name) {
                            next.locked.retain(|entry| entry != &name);
                        } else {
                            next.locked.push(name);
                        }
                    } else if next.favorite.as_ref() == Some(&name) {
                        next.favorite = None;
                    } else {
                        let mut order: Vec<_> = ui.motion.current.iter().map(|row| row.0.clone()).collect();
                        for item in &next.order {
                            if !order.contains(item) { order.push(item.clone()); }
                        }
                        order.retain(|entry| entry != &name);
                        order.insert(0, name.clone());
                        next.order = order;
                        next.favorite = Some(name);
                        ui.scroll = 0; ui.scroll_target = 0;
                    }
                    ui.save_devices(next)?;
                    if let Some(name) = latch { ui.lock_animation = Some((name, Instant::now())); }
                    if let Some(name) = star { ui.star_animation = Some((name, Instant::now())); }
                    Ok::<bool, std::io::Error>(true)
                });
                match changed {
                    Ok(true) => { SendMessageW(h, WM_APP, 0, 0); }
                    Err(_) => device_save_error(h),
                    _ => {}
                }
                return 0;
            }
            if m == WM_LBUTTONUP && drag {
                let saved = UI.with(|v| {
                    let mut a = v.borrow_mut();
                    a.drag = false;
                    let code = a.picker.as_mut().map_or(0, |p| p.release(x, y));
                    a.finish_picker(code)
                });
                ReleaseCapture();
                if let Some(s) = saved {
                    apply(h, s);
                    settings::save(s)
                }
                pacing::wake();
                InvalidateRect(h, null(), 0);
                return 0;
            }
            if editing && m == WM_KEYDOWN {
                let shift = GetKeyState(VK_SHIFT as i32) < 0;
                let edited = UI.with(|v| v.borrow_mut().picker.as_mut().unwrap().edit_key(w as u32, shift));
                if edited { InvalidateRect(h, null(), 0); }
                return 0;
            }
            let inside = editing
                && UI.with(|v| v.borrow().picker.as_ref().is_some_and(|p| p.contains(x, y)));
            if m == WM_MOUSEMOVE && inside {
                UI.with(|v| v.borrow_mut().hover = 999);
                let field = UI.with(|v| v.borrow().picker.as_ref().is_some_and(|p| p.field(x, y)));
                SetCursor(LoadCursorW(
                    null_mut(),
                    if field { IDC_IBEAM } else { IDC_HAND },
                ));
            }
            if editing && (inside || drag) {
                if m == WM_LBUTTONDOWN || (m == WM_MOUSEMOVE && w & 1 != 0 && drag) {
                    let saved = UI.with(|v| {
                        let mut a = v.borrow_mut();
                        a.drag = true;
                        let code = a.picker.as_mut().unwrap().pointer(x, y, m == WM_MOUSEMOVE);
                        a.finish_picker(code)
                    });
                    if m == WM_LBUTTONDOWN { SetCapture(h); }
                    if let Some(s) = saved {
                        apply(h, s);
                        settings::save(s)
                    }
                    pacing::wake();
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            if m == WM_MOUSEMOVE {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                if !matches!(id, 0 | AUTO_LAYOUT_INFO | GPU_MODE_INFO) {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
                UI.with(|v| {
                    let mut a = v.borrow_mut();
                    if w & 1 == 0 {
                        a.drag = false;
                        if a.pressed != 0 {
                            a.pressed = 0;
                            InvalidateRect(h, null(), 0);
                        }
                    }
                    if a.hover != id {
                        a.hover = id;
                        a.hover_at = Some(Instant::now());
                        pacing::wake();
                        InvalidateRect(h, null(), 0);
                    }
                });
                return 0;
            }
            if m == WM_LBUTTONDOWN {
                if id == 0 && !editing && UI.with(|v| {
                    let mut ui = v.borrow_mut();
                    let Some((_, index, pickup_offset)) = ui.card_pickups.iter().rev()
                        .find(|(r, _, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).copied() else {
                        return false;
                    };
                    let Some(name) = ui.motion.current.get(index).map(|row| row.0.clone()) else {
                        return false;
                    };
                    if ui.devices.locked.contains(&name) || ui.hidden.contains(&name) { return false; }
                    ui.device_drag = Some(DeviceDrag {
                        name, start: Instant::now(), origin: (x, y), pointer: (x, y), scroll: ui.scroll, pickup_offset,
                    });
                    true
                }) {
                    SetCapture(h);
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                    // WM_TIMER follows mouse input in the queue, even when a
                    // full render takes longer than one refresh period.
                    SetTimer(h, DEVICE_DRAG_TIMER, 15, None);
                    InvalidateRect(h, null(), 0);
                    return 0;
                }
                UI.with(|v| {
                    let mut a = v.borrow_mut();
                    if a.picker.is_some() {
                        a.picker = None;
                    }
                    a.pressed = id;
                    a.drag = false;
                });
                InvalidateRect(h, null(), 0);
                return 0;
            }
            let id = if m == WM_KEYDOWN {
                match w {
                    116 => 3,
                    27 => 100,
                    84 => 91,
                    _ => 0,
                }
            } else {
                id
            };
            if id == RESTORE_DEVICES || id >= HIDE_DEVICE {
                let result = UI.with(|v| {
                    let mut ui = v.borrow_mut();
                    if ui.pressed != id { return Ok(()); }
                    ui.pressed = 0;
                    let mut hidden = ui.hidden.clone();
                    let mut removing = None;
                    if id == RESTORE_DEVICES {
                        hidden.clear();
                    } else if let Some(row) = ui.motion.current.get(id - HIDE_DEVICE) {
                        if !hidden.contains(&row.0) {
                            hidden.push(row.0.clone());
                            removing = Some(row.0.clone());
                        }
                    }
                    settings::save_hidden(&hidden)?;
                    ui.hidden = hidden;
                    if let Some(name) = removing {
                        ui.trashing.push((name, Instant::now()));
                    } else if id == RESTORE_DEVICES {
                        ui.trashing.clear();
                    }
                    ui.hover = 0;
                    Ok::<(), std::io::Error>(())
                });
                if result.is_err() {
                    MessageBoxW(h, windows_sys::w!("Could not save hidden devices."), windows_sys::w!("Batterino"), MB_OK | MB_ICONERROR);
                }
                PostMessageW(h, WM_APP, 0, 0);
                pacing::wake();
                return 0;
            }
            let old_startup = UI.with(|v| v.borrow().s.startup);
            let mut s = UI.with(|v| {
                let mut a = v.borrow_mut();
                let now = Instant::now();
                a.pressed = 0;
                a.pulse = id;
                a.click = Some(now);
                if matches!(id, 1 | 100) {
                    a.slide = Some(now);
                    a.hover = 0;
                }
                match id {
                    1 if a.picker.is_some() => {
                        a.picker = None;
                    }
                    1 => a.menu = !a.menu,
                    100 => a.menu = false,
                    3 => {
                        a.spin = Some(now);
                        a.done = None;
                        MANUAL.store(true, Ordering::Release);
                    }
                    7 => a.s.pinned = !a.s.pinned,
                    10..=15 => {
                        a.s.theme = id - 10;
                        a.s.theme_rgb = None
                    }
                    20..=25 => {
                        a.s.accent = id - 20;
                        a.s.accent_rgb = None
                    }
                    30..=32 => a.s.layout = id - 30,
                    40..=42 => a.s.style = id - 40,
                    60 | 61 | 303 => {
                        let on = match id { 60 => a.s.compact, 61 => a.s.hide, _ => a.s.gpu };
                        a.start_switch(id, on);
                        match id {
                            60 => a.s.compact = !on,
                            61 => a.s.hide = !on,
                            _ => {
                                a.s.gpu = !on;
                                a.acceleration_change = Some(now);
                            }
                        }
                    }
                    62 => {
                        let on = a.s.tray;
                        a.start_switch(id, on);
                        a.s.tray = !a.s.tray;
                    }
                    300 => {
                        let on = a.s.close_to_tray;
                        a.start_switch(id, on);
                        a.s.close_to_tray = !on;
                    }
                    302 => {
                        let on = a.s.startup;
                        a.start_switch(id, on);
                        a.s.startup = !on;
                    }
                    70 | 71 => a.open_color(id),
                    90 => {
                        let favorite = a.s.favorite;
                        a.s = Settings::default();
                        a.s.favorite = favorite;
                    }
                    91 => {
                        a.s.theme = order::next(a.s.theme);
                        a.s.theme_rgb = None;
                    }
                    _ => {}
                }
                a.s
            });
            if s.startup != old_startup || id == 90 {
                if startup::set(s.startup).is_err() {
                    s.startup = old_startup;
                    UI.with(|v| v.borrow_mut().s.startup = old_startup);
                    MessageBoxW(h, windows_sys::w!("Windows could not update the login setting."), windows_sys::w!("Batterino"), MB_OK | MB_ICONERROR);
                }
            }
            // Window commands can deliver size and move messages to this
            // window. Dispatch them after releasing the UI state borrow.
            match id {
                4 => { PostMessageW(h, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0); }
                5 => {
                    let command = if IsZoomed(h) != 0 { SC_RESTORE } else { SC_MAXIMIZE };
                    PostMessageW(h, WM_SYSCOMMAND, command as usize, 0);
                }
                6 => { PostMessageW(h, WM_CLOSE, 0, 0); }
                _ => {}
            }
            if id == 3 {
                request_refresh();
            }
            if matches!(id, 2 | 7 | 10..=62 | 90 | 91 | 200..=303) {
                apply(h, s);
                settings::save(s);
                let rows = DATA.lock().unwrap().clone();
                let colors = UI.with(|v| v.borrow().colors());
                tray::update(h, s.tray, s.favorite, s.style, colors, &rows);
            }
            pacing::wake();
            InvalidateRect(h, null(), 0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dest = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let (pw, ph) = (r.right, r.bottom);
            if IsIconic(h) == 0 && pw > 0 && ph > 0 {
                let k = window::scale();
                let (ww, hh) = (
                    (pw as f64 / k).round() as i32,
                    (ph as f64 / k).round() as i32,
                );
                let (gpu, fast_paint) = UI.with(|v| {
                    let mut ui = v.borrow_mut();
                    if ui.acceleration_change.is_none_or(|at| at.elapsed() >= ANIMATION_DURATION) {
                        ui.acceleration_active = ui.s.gpu;
                        ui.acceleration_change = None;
                    }
                    let reflow = ui.reflow.as_ref().is_some_and(|reflow| reflow.active(Instant::now()));
                    let new_size = !ui.menu && !ui.motion.current.is_empty()
                        && ui.card_layout.is_some() && ui.client_size != (ww, hh);
                    // This buffer avoids the full-window supersample and
                    // keeps the shrinking meter cheaper to draw each frame.
                    (ui.acceleration_active, ui.sizing || reflow || new_size || !ui.trashing.is_empty())
                });
                let draw = |d| {
                    UI.with(|v| {
                        let mut ui = v.borrow_mut();
                        let phase = ui.phase();
                        let wipe = phase < 1. && ui.target.is_some_and(|p| p[6] != ui.source[6]);
                        if wipe {
                            // Reveal the new accent across the canvas without mixing the hues.
                            ui.accent_layer = Some(false);
                            ui.draw(d, ww, hh);
                            let t = phase * phase * (3. - 2. * phase);
                            let saved = SaveDC(d);
                            IntersectClipRect(d, 0, 0, (ww as f64 * t).round() as i32, hh + 2);
                            ui.accent_layer = Some(true);
                            ui.draw(d, ww, hh);
                            RestoreDC(d, saved);
                            ui.accent_layer = None;
                        } else {
                            ui.draw(d, ww, hh);
                        }
                    })
                };
                if fast_paint {
                    surface::paint_resize(dest, pw, ph, ww, hh, draw);
                } else {
                    surface::finish_resize();
                    surface::paint(dest, pw, ph, ww, hh, gpu, draw);
                }
            }
            EndPaint(h, &ps);
            SetTimer(h, 5, 1200, None);
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
unsafe fn device_save_error(h: HWND) {
    MessageBoxW(h, windows_sys::w!("Could not save device preferences."), windows_sys::w!("Batterino"), MB_OK | MB_ICONERROR);
}
#[test]
fn live_resize_animates_auto_layout_without_restarting() {
    let mut ui = Ui { sizing: true, ..Default::default() };
    ui.motion.current = vec![
        ("Headset".into(), String::new(), Some(50), "headphones"),
        ("Mouse".into(), String::new(), Some(80), "mouse"),
    ];
    unsafe {
        let dest = CreateCompatibleDC(null_mut());
        assert!(!dest.is_null());
        let render = |ui: &mut Ui, width| {
            surface::paint_resize(dest, width, 460, width, 460, |dc| ui.draw(dc, width, 460));
        };
        render(&mut ui, 710);
        assert_eq!(ui.card_layout, Some((false, 2)));
        let old = ui.card_positions["Mouse"].to;
        render(&mut ui, 600);
        assert_eq!(ui.card_layout, Some((true, 1)));
        let start = ui.reflow.as_ref().unwrap().start;
        assert_eq!(ui.card_positions["Mouse"].from, old);
        render(&mut ui, 578);
        let position = &ui.card_positions["Mouse"];
        assert_eq!(position.start, start);
        assert!(position.to[1] > old[1]);
        assert_eq!(position.at(start + ANIMATION_DURATION), position.to);

        ui.sizing = false;
        render(&mut ui, 960);
        assert_eq!(ui.card_layout, Some((false, 2)));
        assert!(ui.reflow.as_ref().unwrap().start > start);

        ui.update_window_state(true);
        render(&mut ui, 1100);
        assert!(ui.maximized && ui.reflow.is_none());
        assert_eq!(ui.card_positions["Mouse"].from, ui.card_positions["Mouse"].to);
        ui.update_window_state(false);
        render(&mut ui, 578);
        assert_eq!(ui.card_layout, Some((true, 1)));
        assert!(ui.reflow.is_none());
        surface::finish_resize();
        DeleteDC(dest);
    }
}
#[test]
fn drag_drop_uses_card_slots_and_nearest_edge_in_gaps() {
    let ui = Ui {
        card_hits: vec![(rect(20, 138, 220, 100), 0), (rect(256, 138, 220, 100), 1)],
        ..Default::default()
    };
    assert_eq!(ui.drop_slot(100, 160), Some(0));
    assert_eq!(ui.drop_slot(330, 160), Some(1));
    assert_eq!(ui.drop_slot(243, 163), Some(0));
    assert_eq!(ui.drop_slot(253, 163), Some(1));
    assert_eq!(ui.drop_slot(330, 132), None);
    assert_eq!(ui.drop_slot(330, 270), None);
}
#[test]
fn drag_window_messages_pick_up_move_and_release() {
    unsafe extern "system" fn test_proc(h: HWND, message: u32, w: usize, l: isize) -> isize {
        match message {
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_TIMER => proc(h, message, w, l),
            // The test supplies its own device rows and avoids writing preferences.
            WM_APP if w == 1 => proc(h, message, w, l),
            WM_APP => 0,
            _ => DefWindowProcW(h, message, w, l),
        }
    }
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        let instance = GetModuleHandleW(null());
        let class = windows_sys::w!("BatterinoDragTest");
        assert_ne!(RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(test_proc), hInstance: instance, lpszClassName: class,
            ..Default::default()
        }), 0);
        let window = CreateWindowExW(0, class, null(), WS_POPUP, 0, 0, 600, 450,
            null_mut(), null_mut(), instance, null());
        assert!(!window.is_null());
        UI.with(|v| {
            let mut ui = v.borrow_mut();
            ui.motion.current = vec![("Mouse".into(), "Connected".into(), Some(50), "mouse")];
            ui.card_hits = vec![(rect(20, 138, 220, 100), 0)];
            ui.card_pickups = vec![(rect(20, 138, 220, 100), 0, (0, 0))];
        });
        let point = |x: i32, y: i32| {
            let scale = window::scale();
            let x = (x as f64 * scale).round() as u16;
            let y = (y as f64 * scale).round() as u16;
            (u32::from(x) | (u32::from(y) << 16)) as isize
        };
        SendMessageW(window, WM_LBUTTONDOWN, 1, point(50, 165));
        assert!(UI.with(|v| v.borrow().device_drag.is_some()));
        UI.with(|v| v.borrow_mut().spin = Some(Instant::now()));
        SendMessageW(window, WM_APP, 1, 0);
        UI.with(|v| {
            let ui = v.borrow();
            assert!(ui.done.is_some());
            assert_eq!(ui.motion.current[0].0, "Mouse");
        });
        SendMessageW(window, WM_MOUSEMOVE, 1, point(80, 190));
        assert!(UI.with(|v| v.borrow().device_drag.as_ref().unwrap().pointer.0 >= 79));
        // Even when no WM_MOUSEMOVE arrives, the drag timer reads the live cursor.
        let mut cursor = POINT::default();
        assert_ne!(GetCursorPos(&mut cursor), 0);
        assert_ne!(ScreenToClient(window, &mut cursor), 0);
        UI.with(|v| v.borrow_mut().device_drag.as_mut().unwrap().pointer = (i32::MIN, i32::MIN));
        SendMessageW(window, WM_TIMER, DEVICE_DRAG_TIMER, 0);
        let sampled = UI.with(|v| v.borrow().device_drag.as_ref().unwrap().pointer);
        assert_ne!(sampled, (i32::MIN, i32::MIN));
        SendMessageW(window, WM_LBUTTONUP, 0, point(80, 190));
        assert!(UI.with(|v| v.borrow().device_drag.is_none() && v.borrow().drop_offset.is_some()));
        UI.with(|v| v.borrow_mut().devices.locked.push("Mouse".into()));
        SendMessageW(window, WM_LBUTTONDOWN, 1, point(50, 165));
        assert!(UI.with(|v| v.borrow().device_drag.is_none()));
        DestroyWindow(window);
        UnregisterClassW(class, instance);
    }
}
fn scroll_step(current: i32, target: i32) -> i32 {
    let remaining = target - current;
    current + remaining.signum() * ((remaining.abs() + 2) / 3)
}

#[test]
fn scrolling_keeps_card_targets_and_settings_hitbox() {
    let mut ui = Ui::default();
    ui.motion.current = (0..60).map(|i| (format!("Device {i}"), "Connected".to_owned(), Some(50), "device")).collect();
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let render = |ui: &mut Ui| surface::paint_resize(dc, 750, 480, 750, 480, |d| ui.draw(d, 750, 480));
        render(&mut ui);
        assert!(ui.scroll_max > 0);
        let before = ui.card_positions["Device 0"].to;
        let settings = ui.hits.iter().find(|(_, id)| *id == 1).unwrap().0;
        ui.scroll = 55;
        ui.scroll_target = 55;
        render(&mut ui);
        assert_eq!(ui.card_positions["Device 0"].to, before);
        let after = ui.hits.iter().find(|(_, id)| *id == 1).unwrap().0;
        assert_eq!([settings.left,settings.top,settings.right,settings.bottom],
                   [after.left,after.top,after.right,after.bottom]);
        surface::finish_resize();
        DeleteDC(dc);
    }
}

#[test]
fn scrolling_eases_to_target_without_overshoot() {
    for target in [0, 60, 1200] {
        let mut position = 300;
        for _ in 0..30 {
            let next = scroll_step(position, target);
            assert!((next - target).abs() <= (position - target).abs());
            position = next;
        }
        assert_eq!(position, target);
    }

}

fn main() {
    unsafe {
        // The login launcher and a manual launch must share one tray owner.
        match Instance::acquire(windows_sys::w!("Local\\Batterino.Dashboard.996eb9eb-89e2-4593-b2b9-b57c7be590e6")) {
            Ok(Some(_instance)) => window::run(Some(proc), monitor),
            Ok(None) => {
                if !std::env::args_os().any(|arg| arg == "--background") {
                    let h = FindWindowW(windows_sys::w!("Batterino"), windows_sys::w!("Batterino"));
                    if !h.is_null() {
                        ShowWindowAsync(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
                        SetForegroundWindow(h);
                    }
                }
            }
            Err(error) => {
                eprintln!("Could not acquire the Batterino instance lock: {error}");
            }
        }
    }
}

struct Instance(HANDLE);

impl Instance {
    unsafe fn acquire(name: windows_sys::core::PCWSTR) -> std::io::Result<Option<Self>> {
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let handle = CreateMutexW(null(), 0, name);
        let status = GetLastError();
        if handle.is_null() {
            return Err(std::io::Error::from_raw_os_error(status as i32));
        }
        let guard = Self(handle);
        if status == ERROR_ALREADY_EXISTS { Ok(None) } else { Ok(Some(guard)) }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0); }
    }
}

#[test]
fn only_one_tray_owner_can_start_and_the_lock_is_released() {
    let name: Vec<u16> = format!("Local\\Batterino.Test.{}", std::process::id())
        .encode_utf16().chain([0]).collect();
    unsafe {
        let first = Instance::acquire(name.as_ptr()).unwrap().unwrap();
        assert!(Instance::acquire(name.as_ptr()).unwrap().is_none());
        drop(first);
        assert!(Instance::acquire(name.as_ptr()).unwrap().is_some());
    }
}
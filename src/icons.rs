use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::*};

#[derive(Default)]
struct Badge {
    size: (i32, i32),
    coverage: Vec<(u8, u8)>,
    pixels: Vec<u32>,
}

impl Badge {
    fn resize(&mut self, w: i32, h: i32) {
        if self.size == (w, h) {
            return;
        }
        self.size = (w, h);
        self.coverage.clear();
        self.pixels.resize((w * h) as usize, 0);
        // Cache 8x8 coverage once per DPI. Tinting then needs just a single pass.
        for j in 0..h {
            for i in 0..w {
                let (mut tile, mut battery) = (0, 0);
                for k in 0..64 {
                    let u = (i as f64 + ((k % 8) as f64 + 0.5) / 8.) * 256. / w as f64;
                    let v = (j as f64 + ((k / 8) as f64 + 0.5) / 8.) * 256. / h as f64;
                    match crate::brand_mark::sample(u, v) {
                        Some(true) => battery += 1,
                        Some(false) => tile += 1,
                        None => {}
                    }
                }
                self.coverage.push((tile, battery));
            }
        }
    }
}

thread_local! {
    static BADGE: std::cell::RefCell<Badge> = std::cell::RefCell::new(Badge::default());
}

pub unsafe fn badge(d: HDC, x: i32, y: i32, sz: i32, accent: u32, bg: u32, accent_tile: bool) {
    if d.is_null() || sz < 1 {
        return;
    }
    let mut pts = [
        POINT { x, y },
        POINT {
            x: x + sz,
            y: y + sz,
        },
    ];
    if LPtoDP(d, pts.as_mut_ptr(), 2) == 0 {
        return;
    }
    let (w, h) = (pts[1].x - pts[0].x, pts[1].y - pts[0].y);
    if !(1..=768).contains(&w) || !(1..=768).contains(&h) {
        return;
    }
    BADGE.with(|cache| {
        let mut raster = cache.borrow_mut();
        raster.resize(w, h);
        let Badge {
            coverage, pixels, ..
        } = &mut *raster;
        let (tile_color, mark_color) = if accent_tile { (accent, bg) } else { (bg, accent) };
        for (pixel, &(a, b)) in pixels.iter_mut().zip(coverage.iter()) {
            let (tile, battery) = (a as u32, b as u32);
            let channel = |shift: u32| {
                (((tile_color >> shift) & 255) * tile
                    + ((mark_color >> shift) & 255) * battery
                    + ((bg >> shift) & 255) * (64 - tile - battery)
                    + 32)
                    >> 6
            };
            *pixel = channel(0) << 16 | channel(8) << 8 | channel(16);
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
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
            pts[0].x,
            pts[0].y,
            w as u32,
            h as u32,
            0,
            0,
            0,
            h as u32,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
        RestoreDC(d, saved);
    });
}

/// Rotate clockwise in logical coordinates, preserving the caller's DPI mapping.
unsafe fn rotate_shape(
    d: HDC,
    kind: &str,
    x: i32,
    y: i32,
    size: i32,
    color: u32,
    bg: u32,
    angle: f64,
) {
    if d.is_null() || size < 1 {
        return;
    }
    if !angle.is_finite() || angle == 0.0 {
        return draw_shape(d, kind, x, y, size, color, bg);
    }
    let saved = SaveDC(d);
    if saved == 0 {
        return draw_shape(d, kind, x, y, size, color, bg);
    }
    if SetGraphicsMode(d, GM_ADVANCED) != 0 {
        let (s, c) = angle.sin_cos();
        let cx = x as f64 + size as f64 * 0.5;
        let cy = y as f64 + size as f64 * 0.5;
        let rotation = XFORM {
            eM11: c as f32,
            eM12: s as f32,
            eM21: -s as f32,
            eM22: c as f32,
            eDx: ((1.0 - c) * cx + s * cy) as f32,
            eDy: ((1.0 - c) * cy - s * cx) as f32,
        };
        ModifyWorldTransform(d, &rotation, MWT_LEFTMULTIPLY);
    }
    draw_shape(d, kind, x, y, size, color, bg);
    RestoreDC(d, saved);
}

unsafe fn trash(d: HDC, x: i32, y: i32, size: i32, color: u32, bg: u32) {
    let mut bounds = [POINT { x, y }, POINT { x: x + size, y: y + size }];
    if LPtoDP(d, bounds.as_mut_ptr(), 2) == 0 { return; }
    let (w, h) = (bounds[1].x - bounds[0].x, bounds[1].y - bounds[0].y);
    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) { return; }
    let mut pixels = Vec::with_capacity((w * h) as usize);
    // Mirror one half of the outline so every pair of columns matches.
    let strokes = [
        (0., 6.5, 9.5, 6.5), (0., 3., 3.2, 3.),
        (3.2, 3., 4.1, 6.5), (7.5, 6.5, 6.5, 19.3),
        (6.5, 19.3, 5.1, 21.), (5.1, 21., 0., 21.),
        (2.5, 10.4, 2.5, 17.2),
    ];
    let edge = 24. / w.min(h) as f64;
    for row in 0..h {
        for col in 0..w {
            let px = ((col as f64 + 0.5) * 24. / w as f64 - 12.).abs();
            let py = (row as f64 + 0.5) * 24. / h as f64;
            let mut distance: f64 = 24.;
            for (ax, ay, bx, by) in strokes {
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                distance = distance.min((px - ax - t * dx).hypot(py - ay - t * dy));
            }
            let alpha = ((0.95 - distance) / edge + 0.5).clamp(0., 1.);
            let ink = super::mix(bg, color, alpha);
            pixels.push(ink.swap_bytes() >> 8);
        }
    }
    paint_pixels(d, bounds[0], w, h, &pixels);
}

unsafe fn paint_pixels(d: HDC, origin: POINT, w: i32, h: i32, pixels: &[u32]) {
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default()
    };
    let saved = SaveDC(d);
    if saved == 0 { return; }
    if GetGraphicsMode(d) == GM_ADVANCED {
        ModifyWorldTransform(d, std::ptr::null(), MWT_IDENTITY);
    }
    SetMapMode(d, MM_TEXT);
    SetViewportOrgEx(d, 0, 0, std::ptr::null_mut());
    SetWindowOrgEx(d, 0, 0, std::ptr::null_mut());
    SetDIBitsToDevice(d, origin.x, origin.y, w as u32, h as u32, 0, 0, 0, h as u32,
        pixels.as_ptr().cast(), &info, DIB_RGB_COLORS);
    RestoreDC(d, saved);
}

// Cache the coverage mask so theme transitions only need to recolor the pixels.
const ICONS: [&str; 25] = ["keyboard", "mouse", "headphones", "controller", "earbuds",
    "microphone", "speaker", "touchpad", "device", "gear", "refresh", "back", "check", "pin", "lock-shackle", "lock-body", "trash", "min", "max", "restore", "exit", "info", "bolt", "star", "star-outline"];
thread_local! {
    static MASKS: std::cell::RefCell<[(i32, f64, Vec<u8>); ICONS.len()]> = Default::default();
}

unsafe fn smooth_icon(dc: HDC, kind: &str, x: i32, y: i32, size: i32, color: u32, bg: u32, angle: f64) -> bool {
    let Some(index) = ICONS.iter().position(|&name| name == kind) else { return false };
    let mut corners = [POINT { x, y }, POINT { x: x + size, y: y + size }];
    if LPtoDP(dc, corners.as_mut_ptr(), 2) == 0 { return false; }
    let n = corners[1].x - corners[0].x;
    if !(1..=256).contains(&n) { return false; }
    MASKS.with(|cache| {
        let mut masks = cache.borrow_mut();
        let (width, rotation, mask) = &mut masks[index];
        if *width != n || *rotation != angle {
            let samples = 8;
            let side = n * samples;
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side, biHeight: -side, biPlanes: 1, biBitCount: 32, ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bm = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bm.is_null() { return false; }
            let d = CreateCompatibleDC(dc);
            if d.is_null() || bits.is_null() {
                if !d.is_null() { DeleteDC(d); }
                DeleteObject(bm);
                return false;
            }
            let old = SelectObject(d, bm);
            PatBlt(d, 0, 0, side, side, BLACKNESS);
            match kind {
                "star" | "star-outline" => {
                    let glyph = if kind == "star" { "★" } else { "☆" };
                    SetBkMode(d, TRANSPARENT as _);
                    super::txt(d, 0, 0, side, side * 22 / 28, 0xffffff, glyph, true);
                }
                "trash" => trash(d, 0, 0, side, 0xffffff, 0),
                "exit" | "min" | "max" | "restore" => draw_caption(d, kind, 0, 0, side, 0xffffff, 0),
                _ => rotate_shape(d, kind, 0, 0, side, 0xffffff, 0, angle),
            }
            GdiFlush();
            let source = std::slice::from_raw_parts(bits.cast::<u32>(), (side * side) as usize);
            mask.clear();
            for row in 0..n {
                for col in 0..n {
                    let mut sum = 0;
                    for j in 0..samples {
                        let start = ((row * samples + j) * side + col * samples) as usize;
                        for p in &source[start..start + samples as usize] { sum += p & 255; }
                    }
                    mask.push((sum / (samples * samples) as u32) as u8);
                }
            }
            *rotation = angle;
            *width = n;
            SelectObject(d, old);
            DeleteObject(bm);
            DeleteDC(d);
        }
        let pixels: Vec<_> = mask.iter().map(|&a| super::mix(bg, color, a as f64 / 255.).swap_bytes() >> 8).collect();
        // The lock body overlaps the previously drawn shackle.
        let skip = if kind == "lock-body" { n * 18 / 48 } else { 0 };
        corners[0].y += skip;
        paint_pixels(dc, corners[0], n, n - skip, &pixels[(skip*n) as usize..]);
        true
    })
}

/// Draw in a square of device pixels. Both colors are Win32 COLORREF values.
/// The caller owns the DC and handles downsampling.
pub unsafe fn icon(dc: HDC, kind: &str, x: i32, y: i32, size: i32, color: u32, bg: u32) {
    if dc.is_null() || size < 1 {
        return;
    }
    animated(dc, kind, x, y, size, color, bg, 0.);
}

pub unsafe fn animated(dc: HDC, kind: &str, x: i32, y: i32, size: i32, color: u32, bg: u32, angle: f64) {
    if smooth_icon(dc, kind, x, y, size, color, bg, angle) { return; }
    match kind {
        "trash" => trash(dc, x, y, size, color, bg),
        "exit" | "min" | "max" | "restore" => draw_caption(dc, kind, x, y, size, color, bg),
        _ => rotate_shape(dc, kind, x, y, size, color, bg, angle),
    }
}
unsafe fn draw_shape(dc: HDC, kind: &str, x: i32, y: i32, size: i32, color: u32, bg: u32) {
    let scale = |v: i32| (v * size + 24) / 48;
    let point = |(u, v): (i32, i32)| POINT {
        x: x + scale(u),
        y: y + scale(v),
    };
    let weight = match kind {
        "bolt" => 2,
        "earbuds" | "controller" => 3,
        "check" | "back" | "refresh" => 5,
        _ => 4,
    };
    let minimum = if matches!(kind, "controller" | "earbuds") { 2 } else { 1 };
    let pen = CreatePen(PS_SOLID, scale(weight).max(minimum), color);
    let brush = CreateSolidBrush(if kind == "bolt" { color } else { bg });
    if pen.is_null() || brush.is_null() {
        if !pen.is_null() {
            DeleteObject(pen);
        }
        if !brush.is_null() {
            DeleteObject(brush);
        }
        return;
    }
    let prev_pen = SelectObject(dc, pen);
    let prev_brush = SelectObject(dc, brush);
    let stroke = |coords: &[(i32, i32)]| {
        let p: Vec<_> = coords.iter().copied().map(point).collect();
        Polyline(dc, p.as_ptr(), p.len() as _);
    };
    let curve = |coords: &[(i32, i32)]| {
        let p: Vec<_> = coords.iter().copied().map(point).collect();
        PolyBezier(dc, p.as_ptr(), p.len() as _);
    };
    let capsule = |left, top, right, bottom, diameter| {
        let a = point((left, top));
        let b = point((right, bottom));
        let d = scale(diameter);
        RoundRect(dc, a.x, a.y, b.x + 1, b.y + 1, d, d);
    };
    match kind {
        "info" => {
            capsule(2, 2, 46, 46, 44);
            stroke(&[(24,11),(24,13)]);
            stroke(&[(24,20),(24,37)]);
        }
        "lock-shackle" => {
            curve(&[(14, 21), (14, 12), (14, 5), (24, 5), (34, 5), (34, 12), (34, 21)]);
        }
        "lock-body" => {
            capsule(8, 20, 40, 43, 8);
            stroke(&[(24, 28), (24, 35)]);
        }
        "pin" => {
            let p = [(18, 4), (39, 13), (38, 17), (32, 17), (27, 28), (32, 34), (30, 37), (6, 26), (7, 23), (15, 23), (21, 12), (16, 8)].map(point);
            let solid = CreateSolidBrush(color);
            let old = SelectObject(dc, solid);
            Polygon(dc, p.as_ptr(), p.len() as i32);
            SelectObject(dc, old);
            DeleteObject(solid);
            stroke(&[(19, 29), (12, 45)]);
        }
        "headphones" => {
            curve(&[
                (5, 31),
                (5, 25),
                (5, 25),
                (5, 23),
                (5, 12),
                (13, 4),
                (24, 4),
                (35, 4),
                (43, 12),
                (43, 23),
                (43, 25),
                (43, 25),
                (43, 31),
            ]);
            capsule(5, 24, 16, 42, 9);
            capsule(32, 24, 43, 42, 9);
        }
        "keyboard" => {
            capsule(3, 10, 45, 38, 9);
            for row in [18, 24] {
                for col in [11, 18, 25, 32, 39] {
                    stroke(&[(col - 1, row), (col, row)]);
                }
            }
            stroke(&[(15, 31), (33, 31)]);
        }
        "controller" => {
            curve(&[(18,12),(15,12),(15,9),(10,11),
                (5,13),(4,21),(3,30),(2,36),(5,40),(10,38),
                (13,37),(15,33),(18,29),(22,29),(26,29),(30,29),
                (33,33),(35,37),(38,38),(43,40),(46,36),(45,30),
                (44,21),(43,13),(38,11),(33,9),(33,12),(30,12),
                (26,12),(22,12),(18,12)]);
            let solid = CreateSolidBrush(color);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SelectObject(dc, solid);
            capsule(9,19,19,21,2);
            capsule(13,15,15,25,2);
            for (u,v) in [(33,16),(28,21),(38,21),(33,26)] {
                let a = point((u-2,v-2));
                let b = point((u+2,v+2));
                Ellipse(dc, a.x, a.y, b.x+1, b.y+1);
            }
            SelectObject(dc, pen);
            SelectObject(dc, brush);
            DeleteObject(solid);
        }
        "earbuds" => {
            let seam = CreatePen(PS_SOLID, (size / 32).max(1), color);
            for side in [-1,1] {
                let mirror = |(x,y): (i32,i32)| (24 + side * (x-24),y);
                curve(&[(26,43),(26,36),(26,30),(26,24),
                    (26,9),(30,4),(36,4),(40,4),(43,6),(45,9),
                    (45,12),(45,14),(45,17),(42,21),(36,23),(32,20)].map(mirror));
                curve(&[(34,17),(31,19),(31,22),(31,25),
                    (31,31),(31,37),(31,43),(31,45),(26,45),(26,43)].map(mirror));
                stroke(&[(32,9),(30,12)].map(mirror));
                stroke(&[(40,12),(40,13)].map(mirror));
                SelectObject(dc, seam);
                stroke(&[(26,40),(31,40)].map(mirror));
                SelectObject(dc, pen);
            }
            DeleteObject(seam);
        }
        "speaker" => {
            capsule(10,4,38,44,9);
            capsule(16,21,32,37,16);
            stroke(&[(22,13),(26,13)]);
        }
        "microphone" => {
            capsule(16,3,32,30,16);
            curve(&[(9,21),(9,42),(39,42),(39,21)]);
            stroke(&[(24,37),(24,44)]);
            stroke(&[(16,44),(32,44)]);
        }
        "touchpad" => {
            capsule(3,7,45,41,9);
            stroke(&[(4,30),(44,30)]);
            stroke(&[(24,30),(24,40)]);
        }
        "device" => {
            capsule(9,4,39,44,10);
            stroke(&[(20,36),(28,36)]);
        }
        "mouse" => {
            capsule(9, 3, 39, 45, 30);
            stroke(&[(24, 12), (24, 20)]);
        }
        "bluetooth" => {
            stroke(&[(11, 12), (36, 33), (23, 44), (23, 4), (36, 15), (11, 36)]);
        }
        "gear" => {
            // Eight teeth, with a short flat crest and a wider valley.
            let mut outline = Vec::with_capacity(33);
            for tooth in 0..8 {
                for (offset, radius) in [(-14, 16.), (-8, 21.), (8, 21.), (14, 16.)] {
                    let a = ((tooth * 45 + offset) as f64).to_radians();
                    outline.push((
                        24 + (radius * a.cos()).round() as i32,
                        24 + (radius * a.sin()).round() as i32,
                    ));
                }
            }
            outline.push(outline[0]);
            stroke(&outline);
            let a = point((17, 17));
            let b = point((31, 31));
            Ellipse(dc, a.x, a.y, b.x + 1, b.y + 1);
        }
        "refresh" => {
            curve(&[
                (40, 16),
                (37, 10),
                (31, 6),
                (24, 6),
                (14, 6),
                (6, 14),
                (6, 24),
                (6, 34),
                (14, 42),
                (24, 42),
                (34, 42),
                (41, 35),
                (42, 26),
            ]);
            stroke(&[(40, 5), (40, 16), (29, 16)]);
        }
        "back" => {
            stroke(&[(38, 24), (10, 24)]);
            stroke(&[(23, 11), (10, 24), (23, 37)]);
        }
        "check" => stroke(&[(6, 25), (18, 37), (42, 11)]),
        "bolt" => {
            let p = [(28, 3), (8, 27), (22, 27), (19, 45), (40, 20), (26, 20)].map(point);
            Polygon(dc, p.as_ptr(), p.len() as _);
        }
        _ => {}
    }
    SelectObject(dc, prev_brush);
    SelectObject(dc, prev_pen);
    DeleteObject(brush);
    DeleteObject(pen);
}

/// Native-style caption glyphs in a 14-unit square, rasterized at the target DPI.
unsafe fn draw_caption(d: HDC, kind: &str, x: i32, y: i32, size: i32, color: u32, bg: u32) {
    if d.is_null() || size < 1 {
        return;
    }
    let mut pts = [
        POINT { x, y },
        POINT {
            x: x + size,
            y: y + size,
        },
    ];
    if LPtoDP(d, pts.as_mut_ptr(), 2) == 0 {
        return;
    }
    let (w, h) = (pts[1].x - pts[0].x, pts[1].y - pts[0].y);
    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
        return;
    }
    let scale = w.min(h) as f64 / 14.0;
    let mut pixels = Vec::with_capacity((w * h) as usize);
    // Signed distance to a rounded square. Subtract the foreground window
    // from the rear one in the restore symbol.
    let square = |u: f64, v: f64, half: f64| {
        let a = u.abs() - half + 1.15;
        let b = v.abs() - half + 1.15;
        (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() + a.max(b).min(0.) - 1.15
    };
    for j in 0..h {
        let v = (j as f64 + 0.5 - h as f64 / 2.) / scale;
        for i in 0..w {
            let u = (i as f64 + 0.5 - w as f64 / 2.) / scale;
            let dist = match kind {
                "min" => (u.abs() - 5.5).max(v.abs() - 0.65),
                "max" => square(u, v, 4.9).abs() - 0.60,
                "restore" => {
                    let front = square(u + 1.25, v - 1.25, 3.75);
                    let rear = square(u - 1.25, v + 1.25, 3.75);
                    front.abs().min(rear.abs().max(-front)) - 0.6
                }
                "exit" => {
                    let cross = (u.abs() - v.abs()).abs() * std::f64::consts::FRAC_1_SQRT_2;
                    (cross - 0.65).max((u.abs() + v.abs() - 10.) * std::f64::consts::FRAC_1_SQRT_2)
                }
                _ => return,
            };
            let alpha = ((0.5 - dist * scale).clamp(0., 1.) * 256.).round() as u32;
            let channel = |s: u32| {
                (((color >> s) & 255) * alpha + ((bg >> s) & 255) * (256 - alpha) + 128) >> 8
            };
            pixels.push(channel(0) << 16 | channel(8) << 8 | channel(16));
        }
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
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
        pts[0].x,
        pts[0].y,
        w as u32,
        h as u32,
        0,
        0,
        0,
        h as u32,
        pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
    );
    RestoreDC(d, saved);
}

use std::f64::consts::TAU;
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::*};

// Convert a GDI COLORREF into a little-endian 32-bit BI_RGB pixel.
fn pixel(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | ((c >> 16) & 255)
}

// Keep a small visible gap between rounded ends until the battery is full.
pub fn visible_level(p: f64, style: usize) -> f64 {
    let p = p.clamp(0., 100.);
    if p < 100. && style != 1 { p.min(96.) } else { p }
}

#[test]
fn incomplete_meters_keep_a_gap() {
    assert_eq!(visible_level(99., 0), 96.);
    assert_eq!(visible_level(99., 2), 96.);
    assert_eq!(visible_level(100., 0), 100.);
    assert_eq!(visible_level(99., 1), 99.);
}

#[inline]
fn blend(a: u32, b: u32, coverage: f64) -> u32 {
    if coverage <= 0.0 {
        return a;
    }
    if coverage >= 1.0 {
        return b;
    }
    let t = (coverage * 256.0).round() as u32;
    let channels = |mask: u32| ((a & mask) * (256 - t) + (b & mask) * t) >> 8 & mask;
    channels(0xff00ffu32) | channels(0xff00u32)
}

/// Render in physical pixels to keep fractional radii and cap positions intact.
/// p is a percentage in [0, 100]. The card under the meter is solid bg.
pub unsafe fn ring(
    d: HDC,
    x: i32,
    y: i32,
    r: i32,
    p: f64,
    c: u32,
    track: u32,
    style: usize,
    bg: u32,
) {
    ring_with_ticks(d, x, y, r, p, c, track, style, bg, 100);
}

pub unsafe fn ring_with_ticks(
    d: HDC, x: i32, y: i32, r: i32, p: f64, c: u32,
    track: u32, style: usize, bg: u32, count: u32,
) {
    if r < 2 {
        return;
    }
    let mut pts = [
        POINT { x, y },
        POINT {
            x: x + 1024,
            y: y + 1024,
        },
    ];
    if LPtoDP(d, pts.as_mut_ptr(), 2) == 0 {
        return;
    }
    let scale = ((pts[1].x - pts[0].x).abs() + (pts[1].y - pts[0].y).abs()) as f64 / 2048.0;
    let radius = r as f64 * scale;
    if radius < 1.0 || radius > 3200.0 {
        return;
    }
    let thick = (radius / 8.0).max(5.0 * scale).min(radius * 0.35);
    let extent = (radius + thick * 0.5 + 1.0).ceil() as i32;
    let side = extent * 2;
    let (base, rail, ink) = (pixel(bg), pixel(track), pixel(c));
    let mut pixels = vec![base; side as usize * side as usize];
    let pct = visible_level(p, style);
    let (sin, cos) = (TAU * pct / 100.0).sin_cos();
    let ticks = style == 1;
    let half = if ticks {
        (radius / 56.0).max(0.55)
    } else {
        thick / 2.0
    };
    let inner = if ticks { radius - thick } else { radius };
    let low = (inner - half - 1.0).max(0.0).powi(2);
    let high = (radius + half + 1.0).powi(2);

    // Visit only the two strips intersecting the annulus on each scanline.
    for (row, line) in pixels.chunks_exact_mut(side as usize).enumerate() {
        let v = extent as f64 - row as f64 - 0.5;
        let outer = (high - v * v).max(0.0).sqrt().ceil() as i32;
        let hole = (low - v * v).max(0.0).sqrt().floor() as i32;
        for i in (-outer..-hole).chain(hole..outer) {
            let u = i as f64 + 0.5;
            let dist = (u * u + v * v).sqrt();
            let out = &mut line[(extent + i) as usize];
            if ticks {
                let count = count.max(1) as f64;
                let angle = u.atan2(v) * (count / TAU);
                let nearest = angle.round();
                let (s, t) = ((angle - nearest) * (TAU / count)).sin_cos();
                let along = dist * t;
                let end = along - along.clamp(inner, radius);
                let gap = ((dist * s).powi(2) + end * end).sqrt();
                let progress = pct * count / 100.0 - nearest.rem_euclid(count);
                *out = blend(base, blend(rail, ink, progress), half + 0.5 - gap);
            } else {
                let edge = (dist - radius).abs();
                let cover = half + 0.5 - edge;
                if cover <= 0.0 {
                    continue;
                }
                // Clockwise from twelve o'clock. Outside the sweep, take the
                // distance to the closer endpoint to form a round cap.
                let before_end = u * cos <= v * sin;
                let filled = if pct <= 50.0 {
                    u >= 0.0 && before_end
                } else {
                    u >= 0.0 || before_end
                };
                let shade = if pct <= 0.0 {
                    rail
                } else if filled || pct >= 100.0 {
                    ink
                } else {
                    let start = u * u + (v - radius).powi(2);
                    let end = (u - radius * sin).powi(2) + (v - radius * cos).powi(2);
                    blend(rail, ink, half + 0.5 - start.min(end).sqrt())
                };
                *out = blend(base, shade, cover);
            }
        }
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = side;
    info.bmiHeader.biHeight = -side;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let saved = SaveDC(d);
    if saved == 0 {
        return;
    }
    // LPtoDP already applied the card transform to the pixel coordinates.
    if GetGraphicsMode(d) == GM_ADVANCED {
        ModifyWorldTransform(d, std::ptr::null(), MWT_IDENTITY);
    }
    SetMapMode(d, MM_TEXT);
    SetViewportOrgEx(d, 0, 0, std::ptr::null_mut());
    SetWindowOrgEx(d, 0, 0, std::ptr::null_mut());
    SetDIBitsToDevice(
        d,
        pts[0].x - extent,
        pts[0].y - extent,
        side as u32,
        side as u32,
        0,
        0,
        0,
        side as u32,
        pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
    );
    RestoreDC(d, saved);
}

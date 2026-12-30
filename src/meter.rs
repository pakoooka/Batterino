use std::f64::consts::TAU;
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::*};

// Convert a GDI COLORREF into a little-endian 32-bit BI_RGB pixel.
fn pixel(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | ((c >> 16) & 255)
}

/// Near full, preserve distinct final bar steps even when a percentage is
/// narrower than one logical pixel.
pub fn bar_width(width: i32, percent: f64) -> i32 {
    if width <= 0 { return 0; }
    let missing = 100. - percent.clamp(0., 100.);
    let gap = (width as f64 * missing / 100.).round() as i32;
    (width - gap.max(missing.ceil().min(3.) as i32)).max(0)
}

// Move the cap centers apart near full charge so the ends stay round.
fn ring_inset(radius: f64, half: f64, sweep: f64) -> f64 {
    if sweep <= TAU / 2. || sweep >= TAU {
        return 0.;
    }
    let half_gap = (TAU - sweep) / 2.;
    let chord_half = radius * half_gap.sin();
    let visible_half_gap = chord_half * 0.8 / (1. + chord_half / half);
    (((half + visible_half_gap) / radius).asin() - half_gap).max(0.)
}

#[test]
fn near_full_bar_steps_remain_distinct_at_each_display_width() {
    for width in [24, 68, 96, 164, 430] {
        assert_eq!(bar_width(width, 0.), 0);
        assert!(bar_width(width, 98.) < bar_width(width, 99.));
        assert!(bar_width(width, 99.) < bar_width(width, 100.));
        assert_eq!(bar_width(width, 100.), width);
    }
}

#[test]
fn ring_caps_cannot_close_the_last_percent() {
    for radius in [14., 47., 120., 300.] {
        let half = radius / 16.;
        let gap = |percent: f64| {
            let sweep = TAU * percent / 100.;
            let half_gap = (TAU - sweep) / 2.;
            2. * (radius * (half_gap + ring_inset(radius, half, sweep)).sin() - half)
        };
        assert!(gap(98.) > gap(99.));
        assert!(gap(99.) > 0.);
        assert_eq!(ring_inset(radius, half, TAU), 0.);
    }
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
    let pct = p.clamp(0., 100.);
    let ticks = style == 1;
    let half = if ticks {
        (radius / 56.0).max(0.55)
    } else {
        thick / 2.0
    };
    let sweep = TAU * pct / 100.;
    let inset = if ticks { 0. } else { ring_inset(radius, half, sweep) };
    let (start_sin, start_cos) = inset.sin_cos();
    let (end_sin, end_cos) = (sweep - inset).sin_cos();
    let wide_sweep = sweep - 2. * inset > TAU / 2.;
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
                let after_start = u * start_cos >= v * start_sin;
                let before_end = u * end_cos <= v * end_sin;
                let filled = if wide_sweep {
                    after_start || before_end
                } else {
                    after_start && before_end
                };
                let shade = if pct <= 0.0 {
                    rail
                } else if filled || pct >= 100.0 {
                    ink
                } else {
                    let start = (u - radius * start_sin).powi(2)
                        + (v - radius * start_cos).powi(2);
                    let end = (u - radius * end_sin).powi(2)
                        + (v - radius * end_cos).powi(2);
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

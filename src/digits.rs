use windows_sys::Win32::{
    Foundation::{RECT, SIZE},
    Graphics::Gdi::*,
};

pub unsafe fn number(
    d: HDC,
    cx: i32,
    cy: i32,
    r: i32,
    z: i32,
    fg: u32,
    from: Option<u8>,
    to: Option<u8>,
    t: f64,
) {
    if r <= 0 || z <= 0 {
        return;
    }
    let saved = SaveDC(d);
    if saved == 0 {
        return;
    }
    let z = z.min((r * 60 / 100).max(1));
    let font = CreateFontW(-z, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 4, 0, crate::face(z));
    SelectObject(d, font);
    SetTextColor(d, fg);
    SetBkMode(d, TRANSPARENT as _);
    let extent = |ch: u8| {
        let mut size = SIZE::default();
        GetTextExtentPoint32W(d, &(ch as u16), 1, &mut size);
        size
    };
    let digit = extent(b'0');
    let percent = extent(b'%').cx;
    let h = digit.cy.max(z);
    let top = cy - h / 2;
    IntersectClipRect(d, cx - r, top, cx + r, top + h);
    let draw = |ch: u8, x: i32, y: i32, width: i32| {
        let mut rc = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + h,
        };
        DrawTextW(
            d,
            &mut (ch as u16),
            1,
            &mut rc,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP,
        );
    };
    if let Some(b) = to {
        let a = from.unwrap_or(b);
        let t = t.clamp(0.0, 1.0);
        let count = |n: u8| {
            if n >= 100 {
                3
            } else if n >= 10 {
                2
            } else {
                1
            }
        };
        let (na, nb) = (count(a), count(b));
        // Align place values on the percent sign and slide the whole group to stay centered.
        let width = (na as f64 + (nb - na) as f64 * t) * digit.cx as f64;
        let anchor = cx + ((width - percent as f64) * 0.5).round() as i32;
        draw(b'%', anchor, top, percent);
        let travel = if b < a { h } else { -h };
        let offset = (travel as f64 * t).round() as i32;
        for i in 0..na.max(nb) {
            let x = anchor - (i + 1) * digit.cx;
            let unit = 10u8.pow(i as u32);
            let old = (i < na).then_some(b'0' + (a / unit) % 10);
            let new = (i < nb).then_some(b'0' + (b / unit) % 10);
            if old == new {
                if let Some(c) = new {
                    draw(c, x, top, digit.cx);
                }
            } else {
                if let Some(c) = old {
                    draw(c, x, top + offset, digit.cx);
                }
                if let Some(c) = new {
                    draw(c, x, top + offset - travel, digit.cx);
                }
            }
        }
    } else {
        let dash = extent(b'-').cx;
        draw(b'-', cx - dash, top, dash);
        draw(b'-', cx, top, dash);
    }
    RestoreDC(d, saved);
    DeleteObject(font);
}

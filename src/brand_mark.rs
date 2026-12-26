// Original Batterino charge gauge artwork. Coordinates use a 256-unit canvas.
// This geometry is shared by the Windows icon, in-app badge, and artwork generator.
fn rounded_rect(x: f64, y: f64, left: f64, top: f64, right: f64, bottom: f64, radius: f64) -> bool {
    let cx = x.clamp(left + radius, right - radius);
    let cy = y.clamp(top + radius, bottom - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

pub fn sample(x: f64, y: f64) -> Option<bool> {
    if !rounded_rect(x, y, 4., 4., 252., 252., 53.) { return None; }
    let terminal = rounded_rect(x, y, 206., 107., 222., 149., 6.);
    let outline = rounded_rect(x, y, 34., 76., 202., 180., 26.)
        && !rounded_rect(x, y, 49., 91., 187., 165., 12.);
    let bars = [(68., 126.), (102., 112.), (136., 98.)].into_iter()
        .any(|(left, top)| rounded_rect(x, y, left, top, left + 22., 158., 5.));
    Some(terminal || outline || bars)
}


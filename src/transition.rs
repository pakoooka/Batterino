// COLORREF stores red in the low byte. Blend the displayed RGB values directly.
fn blend(from: u32, to: u32, t: f64) -> u32 {
    let mut color = 0;
    for shift in [0, 8, 16] {
        let a = ((from >> shift) & 255) as f64;
        let b = ((to >> shift) & 255) as f64;
        color |= ((a + (b - a) * t).round() as u32) << shift;
    }
    color
}

fn hue(c: u32) -> Option<f64> {
    let [r, g, b] = [0, 8, 16].map(|s| ((c >> s) & 255) as f64);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d < 40. { return None; }
    let h = if max == r { (g - b) / d }
        else if max == g { (b - r) / d + 2. }
        else { (r - g) / d + 4. };
    Some((h * 60.).rem_euclid(360.))
}

fn gray(c: u32) -> f64 {
    let [r, g, b] = [0, 8, 16].map(|s| ((c >> s) & 255) as f64);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn color_frame(from: u32, to: u32, t: f64) -> u32 {
    if let (Some(a), Some(b)) = (hue(from), hue(to)) {
        let distance = (a - b).abs();
        if distance.min(360. - distance) > 60. {
            // Fade saturation out and back in to avoid an unwanted third hue.
            let level = ((gray(from) + gray(to)) / 2.).round() as u32;
            let neutral = level * 0x010101;
            return if t < 0.5 { blend(from, neutral, t * 2.) }
                else { blend(neutral, to, (t - 0.5) * 2.) };
        }
    }
    blend(from, to, t)
}

pub fn frame(from: [u32; 9], to: [u32; 9], phase: f64) -> [u32; 9] {
    if phase <= 0. { return from; }
    if phase >= 1. { return to; }
    let t = phase * phase * (3. - 2. * phase);
    std::array::from_fn(|i| match i {
        6 => if t < 0.5 { from[i] } else { to[i] },
        7 => if t < 0.5 { from[i] } else { to[i] },
        _ => color_frame(from[i], to[i], t),
    })
}

#[test]
fn accent_switch_uses_only_endpoints() {
    let purple = 0xff5391u32;
    let orange = 0x0087ffu32;
    for i in 0..=100 {
        let t = i as f64 / 100.;
        let c = frame([purple; 9], [orange; 9], t)[6];
        assert!(c == purple || c == orange);
    }
}

#[test]
fn distant_accents_do_not_pass_through_pink() {
    let purple = 0xff5391u32;
    let orange = 0x0087ffu32;
    let a = hue(purple).unwrap();
    let b = hue(orange).unwrap();
    for i in 1..100 {
        let t = i as f64 / 100.;
        let c = color_frame(purple, orange, t);
        if let Some(h) = hue(c) {
            let expected = if t < 0.5 { a } else { b };
            let distance = (h - expected).abs();
            assert!(distance.min(360. - distance) < 3.);
        }
    }
    let middle = color_frame(purple, orange, 0.5);
    assert_eq!(middle & 255, (middle >> 8) & 255);
    assert_eq!(middle & 255, (middle >> 16) & 255);
}

#[test]
fn direct_crossfade() {
    let a = [0x00FF40; 9];
    let b = [0x00C080; 9];
    assert_eq!(frame(a, b, 0.), a);
    assert_eq!(frame(a, b, 1.), b);
    assert_eq!(frame(a, b, 0.5)[0], 0x00E060);
    for i in 1..100 {
        let phase = i as f64 / 100.;
        let t = phase * phase * (3. - 2. * phase);
        let result = frame(a, b, phase)[0];
        for shift in [0, 8, 16] {
            let x = ((a[0] >> shift) & 255) as f64;
            let y = ((b[0] >> shift) & 255) as f64;
            let actual = ((result >> shift) & 255) as f64;
            assert!((actual - (x * (1. - t) + y * t)).abs() <= 0.50001);
        }
    }
}

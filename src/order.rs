pub const ORDER: [usize; 6] = [0, 5, 1, 2, 3, 4];

pub fn next(current: usize) -> usize {
    match ORDER.iter().position(|&id| id == current) {
        Some(i) => ORDER[(i + 1) % ORDER.len()],
        None => ORDER[0],
    }
}

#[test]
fn cycles_in_display_order() {
    let mut current = 0;
    for expected in [5, 1, 2, 3, 4, 0] {
        current = next(current);
        assert_eq!(current, expected);
    }
}

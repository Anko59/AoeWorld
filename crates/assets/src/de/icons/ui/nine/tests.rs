use super::*;

/// A panel whose every pixel encodes its own position, so a cut shows where it came from.
fn panel(width: u16, height: u16) -> Planes {
    let mut planes = Planes::blank(width, height, 0, 0);
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            let at = (y * usize::from(width) + x) * 4;
            planes.color[at..at + 4].copy_from_slice(&[
                x as u8,
                (x >> 8) as u8 * 16 + y as u8,
                y as u8,
                255,
            ]);
        }
    }
    planes
}

#[test]
fn transparent_margins_are_cropped_before_cutting() {
    let inner = panel(400, 240);
    let mut padded = Planes::blank(420, 250, 0, 0);
    for y in 0..240 {
        let from = y * 400 * 4;
        let to = ((y + 6) * 420 + 11) * 4;
        padded.color[to..to + 400 * 4].copy_from_slice(&inner.color[from..from + 400 * 4]);
    }
    assert_eq!(
        cut(&padded, Kind::Parchment).unwrap().color,
        cut(&inner, Kind::Parchment).unwrap().color
    );
}

#[test]
fn an_empty_or_small_panel_is_refused() {
    assert!(cut(&Planes::blank(400, 240, 0, 0), Kind::Parchment).is_err());
    assert!(cut(&panel(300, 240), Kind::Parchment).is_err());
    assert!(cut(&panel(400, 150), Kind::Parchment).is_err());
    assert!(cut(&panel(400, 200), Kind::Stone).is_err());
}

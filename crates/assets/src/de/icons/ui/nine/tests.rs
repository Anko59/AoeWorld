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

fn pixel(planes: &Planes, x: usize, y: usize) -> [u8; 4] {
    let at = (y * usize::from(planes.width) + x) * 4;
    planes.color[at..at + 4].try_into().unwrap()
}

#[test]
fn a_cut_is_192_square_and_its_right_column_mirrors_the_left() {
    let source = panel(400, 240);
    for kind in [Kind::Parchment, Kind::Stone, Kind::Table] {
        let frame = cut(&source, kind).unwrap();
        assert_eq!((frame.width, frame.height), (192, 192), "{kind:?}");
        assert_eq!(frame.color.len(), 192 * 192 * 4);
        for y in 0..192 {
            for x in 0..BORDER {
                assert_eq!(
                    pixel(&frame, x, y),
                    pixel(&frame, 191 - x, y),
                    "{kind:?} {x},{y}"
                );
            }
        }
    }
}

#[test]
fn borders_come_from_the_left_and_top_of_the_panel_and_the_centre_from_inside() {
    let source = panel(400, 240);
    let frame = cut(&source, Kind::Parchment).unwrap();
    // Corner, top edge, left edge and bottom-left corner.
    assert_eq!(pixel(&frame, 3, 5), pixel(&source, 3, 5));
    assert_eq!(pixel(&frame, 48 + 2, 7), pixel(&source, 48 + 40 + 2, 7));
    assert_eq!(pixel(&frame, 6, 48 + 4), pixel(&source, 6, 48 + 20 + 4));
    assert_eq!(pixel(&frame, 6, 192 - 3), pixel(&source, 6, 240 - 3));
    // The parchment centre starts a third in and half-way down, minus half the sample.
    assert_eq!(pixel(&frame, 48, 48), pixel(&source, 400 / 3, 120 - 48));
    // The stone centre avoids the emblem in the middle.
    let stone = cut(&source, Kind::Stone).unwrap();
    assert_eq!(
        pixel(&stone, 48 + 5, 48 + 9),
        pixel(&source, 62 + 5, 108 + 9)
    );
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

#[test]
fn nine_slice_ids_name_their_kind() {
    assert_eq!(
        Kind::of_id("de/interface/nine/ASIA-parchment.png"),
        Some(Kind::Parchment)
    );
    assert_eq!(
        Kind::of_id("de/interface/nine/GREEK-stone.png"),
        Some(Kind::Stone)
    );
    assert_eq!(
        Kind::of_id("de/interface/nine/WEST-table.png"),
        Some(Kind::Table)
    );
    assert_eq!(Kind::of_id("de/interface/panels/WEST/topbar.png"), None);
}

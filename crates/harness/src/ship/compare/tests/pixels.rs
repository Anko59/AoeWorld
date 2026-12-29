use crate::ship::compare::pixels::{self, Image, Rect};

pub(super) fn solid(width: u32, height: u32, color: [u8; 4]) -> Image {
    Image::filled(width, height, color)
}

pub(super) fn paint(image: &mut Image, rect: Rect, color: [u8; 4]) {
    for y in rect.y..rect.y + rect.h {
        for x in rect.x..rect.x + rect.w {
            let i = (y as usize * image.width as usize + x as usize) * 4;
            image.rgba[i..i + 4].copy_from_slice(&color);
        }
    }
}
#[test]
fn pngs_round_trip_and_oversize_is_refused() {
    let mut image = solid(5, 4, [1, 2, 3, 255]);
    paint(
        &mut image,
        Rect {
            x: 1,
            y: 1,
            w: 2,
            h: 2,
        },
        [200, 100, 50, 255],
    );
    assert_eq!(
        Image::decode(&image.encode().expect("encode")).expect("decode"),
        image
    );
    assert!(Image::decode(b"not a png").is_err());
    let huge = solid(pixels::MAX_SIDE + 1, 1, [0; 4])
        .encode()
        .expect("encode");
    assert!(
        Image::decode(&huge)
            .expect_err("too wide")
            .contains("outside")
    );
}

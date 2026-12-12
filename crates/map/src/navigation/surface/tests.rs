use super::*;
use crate::RegionChunk;

#[test]
fn coastlines_and_cliffs_match_independent_directed_steps() {
    let mut surface = Surface::new();
    let mut cells = [None; LEN];
    for y in 0..WIDTH {
        for x in 0..WIDTH {
            let k = (37 * x + y * 101 + 17 * x * y) % 29;
            if k < 5 {
                continue;
            }
            let h = match k {
                5 => i16::MIN,
                6 => i16::MAX,
                _ => (k % 5) as i16 - 2,
            };
            surface.include(x, y, h);
            cells[y * WIDTH + x] = Some(h);
        }
    }
    let masks = surface.masks();
    for y in 1..=EDGE {
        for x in 1..=EDGE {
            let here = cells[y * WIDTH + x];
            let clear = |dx, dy| {
                let nx = (x as i32 + dx) as usize;
                let ny = (y as i32 + dy) as usize;
                here.zip(cells[ny * WIDTH + nx])
                    .is_some_and(|(a, b)| (i32::from(a) - i32::from(b)).abs() <= 1)
            };
            let mut expected = 0u8;
            for (bit, (dx, dy)) in RegionChunk::STEP_OFFSETS.into_iter().enumerate() {
                if clear(dx, dy) && (dx == 0 || dy == 0 || clear(dx, 0) && clear(0, dy)) {
                    expected |= 1 << bit;
                }
            }
            assert_eq!(masks[(y - 1) * EDGE + x - 1], expected, "at {x}, {y}");
        }
    }
}

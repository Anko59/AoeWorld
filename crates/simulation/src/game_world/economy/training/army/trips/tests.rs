//! Filing closed ground by place must not change what a walk crosses.
use super::*;

fn walk(points: &[(i32, i32)]) -> Walk {
    Walk {
        length: 0,
        points: points.iter().map(|&(x, y)| TileCoord::new(x, y)).collect(),
    }
}

/// What the filed lookup must answer: the segments against every area.
fn any_meets(walk: &Walk, area: TileRect) -> bool {
    let at = |tile: &TileCoord| (i64::from(tile.x), i64::from(tile.y));
    let min = (i64::from(area.min.x) - 1, i64::from(area.min.y) - 1);
    let max = (i64::from(area.max.x), i64::from(area.max.y));
    let mut ends = walk.points.iter().zip(walk.points.iter().skip(1));
    ends.any(|(a, b)| meets(at(a), at(b), min, max))
}

#[test]
fn ground_closing_is_found_along_steep_and_slanting_walks() {
    let mut state = 7_u32;
    let mut random = |below: u32| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((state >> 8) % below) as i32
    };
    let mut walks = vec![
        walk(&[(15, 0), (16, 100)]),
        walk(&[(16, 100), (15, 0)]),
        walk(&[(14, 90), (33, 0)]),
    ];
    for _ in 0..200 {
        let start = (random(96), random(160));
        let across = [3, 20, 90][random(3) as usize];
        walks.push(walk(&[start, (start.0 + random(across), random(160))]));
    }
    for walk in &walks {
        for _ in 0..300 {
            let (x, y) = (random(100), random(165));
            let area = TileRect::from_xywh(x, y, 1, 1);
            let filed = Closed::new(std::iter::once((area, None)));
            assert_eq!(
                filed.crosses(walk, PlayerId(0)),
                any_meets(walk, area),
                "{:?} {x},{y}",
                walk.points
            );
        }
    }
}

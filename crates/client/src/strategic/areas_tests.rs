use super::*;

const ME: PlayerId = PlayerId(3);
const RIVAL: PlayerId = PlayerId(1);

fn spans(player: PlayerId, [x0, y0, x1, y1]: [i32; 4]) -> Vec<HoldingSpan> {
    (y0..y1)
        .map(|y| HoldingSpan { player, y, x0, x1 })
        .collect()
}

fn zone(rects: &[[i32; 4]]) -> Rows {
    let mut rows = Rows::new();
    for &[x0, y0, x1, y1] in rects {
        add(&mut rows, x0, y0, x1, y1);
    }
    rows
}

fn owner(areas: &[HoldingSpan], x: i32, y: i32) -> Vec<PlayerId> {
    areas
        .iter()
        .filter(|s| (s.y..s.y + CELL).contains(&y) && (s.x0..s.x1).contains(&x))
        .map(|s| s.player)
        .collect()
}

fn tiles(areas: &[HoldingSpan], player: PlayerId) -> i32 {
    areas
        .iter()
        .filter(|s| s.player == player)
        .map(|s| (s.x1 - s.x0) * CELL)
        .sum()
}

#[test]
fn two_touching_domains_with_ponds_and_a_seam_become_one_filled_area() {
    // Two managers' zones 8 tiles apart, one around a 60 x 60 forest nobody walks.
    let zones = zone(&[
        [0, 0, 100, 20],
        [0, 20, 20, 80],
        [80, 20, 100, 80],
        [0, 80, 100, 100],
        [108, 0, 200, 100],
    ]);
    let areas = Areas::default().refresh(&[], 1, ME, zones);
    for (x, y) in [(50, 50), (104, 50), (10, 10), (150, 50)] {
        assert_eq!(owner(&areas, x, y), [ME], "{x},{y}");
    }
    // One run per row: no inner border is left to draw.
    assert_eq!(areas.len(), 100 / CELL as usize);
    assert_eq!(tiles(&areas, ME), 200 * 100);
}

#[test]
fn a_bay_with_a_narrow_mouth_is_filled_and_an_open_one_is_not() {
    let bay = |mouth: i32| {
        zone(&[
            [0, 0, 100, 20],
            [0, 20, 20, 100],
            [0, 100, 100, 120],
            [96, 20, 100, 60 - mouth / 2],
            [96, 60 + mouth / 2, 100, 100],
        ])
    };
    let narrow = Areas::default().refresh(&[], 1, ME, bay(20));
    assert_eq!(owner(&narrow, 50, 60), [ME]);
    assert_eq!(owner(&narrow, 90, 60), [ME]);
    assert!(owner(&narrow, 130, 60).is_empty());
    let open = Areas::default().refresh(&[], 1, ME, bay(60));
    assert!(owner(&open, 50, 60).is_empty());
}

#[test]
fn a_rival_inside_the_domain_keeps_its_land_and_nothing_is_drawn_twice() {
    let mut held = spans(RIVAL, [40, 40, 50, 50]);
    held.extend(spans(ME, [10, 10, 20, 20]));
    let areas = Areas::default().refresh(&held, 1, ME, zone(&[[0, 0, 100, 100]]));
    assert_eq!(owner(&areas, 45, 45), [RIVAL]);
    for y in (0..100).step_by(7) {
        for x in (0..100).step_by(3) {
            assert_eq!(owner(&areas, x, y).len(), 1, "{x},{y}");
        }
    }
}

#[test]
fn two_realms_that_meet_inside_a_cell_leave_no_bare_strip() {
    let mut held = spans(RIVAL, [51, 0, 100, 40]);
    held.extend(spans(ME, [0, 0, 51, 40]));
    let areas = Areas::default().refresh(&held, 1, ME, Rows::new());
    for x in 0..100 {
        assert_eq!(owner(&areas, x, 20).len(), 1, "{x}");
    }
    assert_eq!(owner(&areas, 48, 20), [ME]);
    assert_eq!(owner(&areas, 52, 20), [RIVAL]);
}

#[test]
fn a_wide_lake_stays_open_and_scraps_go_unless_someone_lives_there() {
    let shore = [
        [0, 0, 400, 20],
        [0, 20, 20, 380],
        [380, 20, 400, 380],
        [0, 380, 400, 400],
        [500, 0, 510, 10],
        [600, 0, 610, 10],
    ];
    let areas = Areas::default().refresh(&spans(ME, [602, 2, 608, 8]), 1, ME, zone(&shore));
    assert!(owner(&areas, 200, 200).is_empty());
    assert!(owner(&areas, 505, 5).is_empty());
    assert_eq!(owner(&areas, 605, 5), [ME]);
}

#[test]
fn a_far_village_keeps_its_own_border_and_a_repeat_gives_the_same_areas() {
    let mut held = spans(RIVAL, [0, 0, 10, 10]);
    held.extend(spans(RIVAL, [60, 0, 70, 10]));
    let mut areas = Areas::default();
    let first = areas.refresh(&held, 1, ME, Rows::new());
    assert!(owner(&first, 35, 5).is_empty());
    assert_eq!(tiles(&first, RIVAL), 200);
    assert_eq!(areas.refresh(&held, 1, ME, Rows::new()), first);
    assert!(areas.refresh(&[], 1, ME, Rows::new()).is_empty());
}

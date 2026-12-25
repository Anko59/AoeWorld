//! Men left far behind an army whose route ends long before theirs: the way round a wall
//! leads away from the goal, so only their own routes and their retries can bring them in.
use super::*;

/// `behind` men stand four to a tile west of the wall's place, fifty comrades 40 tiles ahead
/// of them. All are sent east together; the shared route starts on the far side of the wall.
fn late_men_arrive(behind: usize, wall: bool) -> Result<(), String> {
    let mut w = wide_world();
    if wall {
        for y in 75..=125 {
            w.economy.blocked_tiles.insert(TileCoord::new(102, y));
        }
        w.prepare_navigation(&|| false).unwrap();
    }
    let mut men: Vec<_> = (0..behind.div_ceil(4))
        .flat_map(|n| {
            let tile = (92 + n as i32 % 5, 98 + n as i32 / 5);
            crowd(&mut w, tile, (behind - 4 * n).min(4))
        })
        .collect();
    men.extend((0..50).flat_map(|n| crowd(&mut w, (138 + n % 5, 95 + n / 5), 1)));
    let goal = center(170, 100);
    w.issue_formation_move(PlayerId(0), &men, Formation::Line, goal, false, false)
        .unwrap();
    all_arrive(&mut w, &men, goal, 300)
}

/// Control: with open ground the men behind simply follow.
#[test]
fn men_far_behind_on_open_ground_reach_an_army_that_arrives_first() {
    assert_eq!(late_men_arrive(100, false), Ok(()));
}

/// A way that first leads away from the goal is no reason to stay behind.
#[test]
fn a_few_men_behind_a_wall_walk_round_it_after_the_army_has_arrived() {
    assert_eq!(late_men_arrive(12, true), Ok(()));
}

/// Many men asking for their own way in the same ticks are all served in the end.
#[test]
fn a_hundred_men_behind_a_wall_all_get_their_own_way_round_it() {
    assert_eq!(late_men_arrive(100, true), Ok(()));
}

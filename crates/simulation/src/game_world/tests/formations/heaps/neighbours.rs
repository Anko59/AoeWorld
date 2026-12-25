//! Neighbours at a two-tile gap: groups with one goal do not brush through each other, and
//! comrades at rest stand in the way. No tile starts with more than 20 men.
use super::*;

/// A wall across the way at x = 120, open on the two tiles y = 100 and 101.
fn wall_with_gap(w: &mut GameWorld) {
    for y in (60..140).filter(|y| !(100..=101).contains(y)) {
        w.economy.blocked_tiles.insert(TileCoord::new(120, y));
    }
    w.prepare_navigation(&|| false).unwrap();
}

/// A hundred men, 20 to a tile, sent through the gap to one goal as `groups` groups whose
/// men stand mixed among each other; `resting` comrades a tile stay in the gap and behind it.
fn through_the_gap(groups: usize, resting: usize) -> Result<(), String> {
    let mut w = wide_world();
    wall_with_gap(&mut w);
    for x in 120..124 {
        for y in 100..102 {
            crowd(&mut w, (x, y), resting);
        }
    }
    let men: Vec<_> = (98..103)
        .flat_map(|y| crowd(&mut w, (110, y), 20))
        .collect();
    let goal = center(140, 100);
    for group in 0..groups {
        let ids: Vec<_> = men.iter().copied().skip(group).step_by(groups).collect();
        w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
            .unwrap();
    }
    all_arrive(&mut w, &men, goal, 240)
}

/// Control: one group passes an empty gap.
#[test]
fn one_group_passes_a_two_tile_gap() {
    assert_eq!(through_the_gap(1, 0), Ok(()));
}

/// The same men as five groups with the same goal pass it too.
#[test]
fn five_groups_with_one_goal_pass_a_two_tile_gap() {
    assert_eq!(through_the_gap(5, 0), Ok(()));
}

/// Comrades at rest in the gap and behind it let one group through.
#[test]
fn one_group_passes_comrades_at_rest_in_the_gap() {
    assert_eq!(through_the_gap(1, 5), Ok(()));
}

/// Comrades at rest in the gap and behind it let five groups through.
#[test]
fn five_groups_pass_comrades_at_rest_in_the_gap() {
    assert_eq!(through_the_gap(5, 5), Ok(()));
}

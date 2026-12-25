//! One large block narrows to files at a gap in a row of houses: its column is much longer than
//! the block, and its anchor marches on while the rear is still in front of the houses.
use super::*;

/// 150 men, one to a tile, walk east to `goal_x` through houses two tiles deep across their way.
/// `gap` names the rows of tiles left open in the houses; without it there are no houses.
fn marched_east(gap: Option<std::ops::RangeInclusive<i32>>, goal_x: i32) -> Result<(), String> {
    let mut w = wide_world();
    if let Some(gap) = gap {
        for y in (40..160).filter(|y| !gap.contains(y)) {
            for x in 130..132 {
                w.economy.blocked_tiles.insert(TileCoord::new(x, y));
            }
        }
        w.prepare_navigation(&|| false).unwrap();
    }
    let men: Vec<_> = (0..150)
        .flat_map(|n| crowd(&mut w, (100 + n % 15, 95 + n / 15), 1))
        .collect();
    let goal = center(goal_x, 100);
    w.issue_formation_move(PlayerId(0), &men, Formation::Line, goal, false, false)
        .unwrap();
    all_arrive(&mut w, &men, goal, 300)
}

/// Control: the same march with no houses on the way.
#[test]
fn a_large_block_crosses_open_ground() {
    assert_eq!(marched_east(None, 190), Ok(()));
}

#[test]
fn a_large_block_files_through_a_two_tile_gap_between_houses() {
    assert_eq!(marched_east(Some(99..=100), 190), Ok(()));
}

#[test]
fn a_large_block_files_through_a_one_tile_gap_between_houses() {
    assert_eq!(marched_east(Some(100..=100), 190), Ok(()));
}

/// The anchor reaches the goal while most of the column has yet to pass the gap.
#[test]
fn a_large_block_gets_through_a_gap_shortly_before_its_goal() {
    assert_eq!(marched_east(Some(99..=100), 151), Ok(()));
}

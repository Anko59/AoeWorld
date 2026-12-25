//! The ground itself: corners of houses, with no tile anywhere near overfull.
use super::*;
use aoe_core::TileRect;

fn houses(w: &mut GameWorld, walls: &[TileRect]) {
    for &wall in walls {
        w.insert_building(PlayerId(0), BuildingKind::House, wall, true)
            .unwrap();
    }
    w.prepare_navigation(&|| false).unwrap();
}

/// A man whose place and road lie behind a wall finds the way out of the pocket by himself.
#[test]
fn a_man_in_a_pocket_of_houses_gets_out_and_arrives() {
    let mut w = wide_world();
    let mut men = army(&mut w, 40);
    men.push(
        w.spawn_kind(PlayerId(0), UnitKind::Militia, center(40, 60))
            .unwrap(),
    );
    // The pocket opens nine tiles to the west only; the army goes east, north of it.
    houses(
        &mut w,
        &[
            TileRect::from_xywh(32, 59, 10, 1),
            TileRect::from_xywh(32, 61, 10, 1),
            TileRect::from_xywh(41, 60, 1, 1),
        ],
    );
    let goal = center(100, 43);
    w.issue_formation_move(PlayerId(0), &men, Formation::Line, goal, false, false)
        .unwrap();
    assert_eq!(all_arrive(&mut w, &men, goal, 180), Ok(()));
}

/// Six of `kind` pass two walls whose one-tile gaps are four tiles apart.
fn round_two_corners(kind: UnitKind) -> Result<(), String> {
    let mut w = wide_world();
    let men: Vec<_> = (0..6)
        .map(|n| {
            w.spawn_kind(PlayerId(0), kind, center(40 + n % 3, 43 + n / 3))
                .unwrap()
        })
        .collect();
    houses(
        &mut w,
        &[
            TileRect::from_xywh(55, 20, 1, 24),
            TileRect::from_xywh(55, 45, 1, 45),
            TileRect::from_xywh(58, 20, 1, 28),
            TileRect::from_xywh(58, 49, 1, 41),
        ],
    );
    let goal = center(75, 46);
    w.issue_formation_move(PlayerId(0), &men, Formation::Line, goal, false, false)
        .unwrap();
    all_arrive(&mut w, &men, goal, 240)
}

/// Control: narrow bodies get round the corners.
#[test]
fn foot_soldiers_get_round_the_corners_of_houses() {
    assert_eq!(round_two_corners(UnitKind::Militia), Ok(()));
}

/// The army's road passes no corner that a horse cannot.
#[test]
fn knights_get_round_the_corners_of_houses() {
    assert_eq!(round_two_corners(UnitKind::Knight), Ok(()));
}

/// The widest body, nearly as wide as the gap, gets through too.
#[test]
fn rams_get_round_the_corners_of_houses() {
    assert_eq!(round_two_corners(UnitKind::BatteringRam), Ok(()));
}

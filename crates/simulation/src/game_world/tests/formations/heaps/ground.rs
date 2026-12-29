//! The ground itself: corners of houses, with no tile anywhere near overfull.
use super::*;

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

/// The army's road passes no corner that a horse cannot.
#[test]
fn knights_get_round_the_corners_of_houses() {
    assert_eq!(round_two_corners(UnitKind::Knight), Ok(()));
}

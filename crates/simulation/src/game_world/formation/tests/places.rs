//! Who gets which ground when part of a block is blocked.
use super::*;
use crate::game_world::terrain_fixtures::{build, trees};

/// A wood over one flank must not cost the others their own slots: the
/// members of that flank are served first, and took the open middle.
#[test]
fn members_with_an_open_slot_keep_it_when_a_flank_stands_in_a_wood() {
    let mut f = build("army-woods");
    let w = &mut f.world;
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    trees(w, TileRect::from_xywh(20, 60, 12, 40));
    let ids = (0..300)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                at(34 + n % 20, 100 + n / 20),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, at(32, 80), false, false)
        .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    let group = &w.formations[&leader];
    let (mut open, mut blocked) = (0, 0);
    for m in &group.members {
        let own = layout::oriented(group.destination, m.offset, group.heading);
        let kind = UnitKind::Militia;
        if !w.body_position_clear(kind, own) {
            blocked += 1;
            assert_ne!(m.goal, own);
        } else if w.slot_reach(kind, group.destination, own) == own {
            open += 1;
            assert_eq!(m.goal, own, "an open slot was taken from its member");
        }
    }
    assert!(
        open > 40 && blocked > 10,
        "fixture: {open} open, {blocked} blocked"
    );
}

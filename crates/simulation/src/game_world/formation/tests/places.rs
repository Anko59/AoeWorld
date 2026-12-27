//! Who gets which ground when part of a block is blocked.
use super::*;
use crate::game_world::terrain_fixtures::{build, trees};

/// A wood over one flank costs nobody a place: the ranks are laid over the
/// open ground, and every man gets the place in them he was given.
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
    let kind = UnitKind::Militia;
    for m in &group.members {
        let own = layout::oriented(group.destination, m.offset, group.heading);
        assert_eq!(m.goal, own, "an open slot was taken from its member");
        assert!(w.body_position_clear(kind, own));
        assert_eq!(w.slot_reach(kind, group.destination, own), own);
    }
    // As many files to the other side would stand in the wood.
    let across = |m: &Member| m.offset.x;
    let left = group.members.iter().map(across).min().unwrap();
    let right = group.members.iter().map(across).max().unwrap();
    let mirrored = |x: i32| {
        let at = WorldPosition::new(-x, 0);
        layout::oriented(group.destination, at, group.heading)
    };
    let shut = [left, right].map(|x| {
        let at = mirrored(x);
        w.static_clearance(kind, at.tile_floor()) == 0 || !w.body_position_clear(kind, at)
    });
    let heading = group.heading;
    assert!(
        shut.contains(&true),
        "fixture: no wood beside the ranks: {left} to {right}, {shut:?}, {heading:?}"
    );
}

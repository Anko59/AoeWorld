//! A member whose final slot lies deep in a wood (#1789).
use super::*;
use crate::game_world::terrain_fixtures::{build, trees};

#[test]
fn a_member_with_no_landing_near_its_slot_is_not_left_idle_where_it_stands() {
    let mut f = build("army-woods");
    let w = &mut f.world;
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    // The member stands in a one-tile clearing inside a wood; its slot is
    // deep in the same wood.
    for rect in [
        TileRect::from_xywh(24, 94, 13, 6),
        TileRect::from_xywh(24, 101, 13, 7),
        TileRect::from_xywh(24, 109, 13, 5),
        TileRect::from_xywh(24, 108, 6, 1),
        TileRect::from_xywh(31, 108, 6, 1),
        TileRect::from_xywh(24, 100, 6, 1),
        TileRect::from_xywh(31, 100, 6, 1),
    ] {
        trees(w, rect);
    }
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(30, 100))
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &[id],
        Formation::Line,
        at(30, 80),
        false,
        false,
    )
    .unwrap();
    let slot = WorldPosition::new(30 * 1024 + 8, 108 * 1024 + 512);
    w.formations.get_mut(&id).unwrap().members[0].goal = slot;
    let placed = w.place_arrived_group(id, &mut Vec::new());
    let unit = w.unit(id).unwrap();
    assert!(
        (!placed || path::distance(unit.position, slot) <= 3 * 1024),
        "left idle at {:?}, {} units from its slot",
        unit.position,
        path::distance(unit.position, slot)
    );
}

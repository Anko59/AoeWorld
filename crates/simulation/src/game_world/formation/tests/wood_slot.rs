//! A member whose final slot lies deep in a wood (#1789).
use super::*;
use crate::game_world::terrain_fixtures::{build, trees};

#[test]
fn a_paid_column_rejoins_at_the_goal_when_a_town_has_taken_a_flank() {
    let mut w = GameWorld::new(WorldConfig::new(192, 192, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let player = PlayerId(0);
    let men = [36, 32].map(|x| w.spawn_militia(player, at(x, 120)).unwrap());
    w.set_human_seats(&[PlayerId(1)]);
    let centre = at(30, 60);
    w.issue_formation_move(player, &men, Formation::Line, centre, false, false)
        .unwrap();
    let leader = w.units[w.lookup[&men[0]]].formation.unwrap();
    // At the end of the paid leg, the two outside files of a wider army.
    // The second man's original place is still open and belongs to him.
    let g = w.formations.get_mut(&leader).unwrap();
    g.column_since = Some(0);
    g.members[0].goal = at(36, 60);
    g.members[1].goal = at(32, 60);
    let [flank, inside] = [g.members[0].id, g.members[1].id];
    // A town grew over the first place. A house in the direct line from
    // his old position is far from the goal and off the column's road.
    for (x, y) in [33, 35, 37]
        .into_iter()
        .flat_map(|x| [57, 59, 61].map(|y| (x, y)))
        .chain([(35, 91)])
    {
        w.insert_building(
            player,
            crate::BuildingKind::House,
            TileRect::from_xywh(x, y, 2, 2),
            true,
        )
        .unwrap();
    }
    let searches = w.route_metrics.searches_started;
    assert!(w.place_arrived_group(leader, &mut Vec::new()));
    let next = w.unit(flank).unwrap().position;
    assert!(path::distance(next, centre) <= 3 * 1024, "{next:?}");
    assert!(w.tile_passable(next.tile_floor()));
    assert_eq!(w.unit(inside).unwrap().position, at(32, 60));
    assert!(path::distance(next, at(32, 60)) >= 512);
    assert_eq!(w.route_metrics.searches_started, searches);
}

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

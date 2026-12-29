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

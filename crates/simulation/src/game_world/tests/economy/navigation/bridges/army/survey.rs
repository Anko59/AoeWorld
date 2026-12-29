//! Pick the first crossing before the formation sets off.
use super::*;

#[test]
fn an_ai_army_uses_the_standing_bridge_without_an_engineer() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 0);
    world.set_human_seats(&[PlayerId(1)]);
    let span = aoe_core::BridgeSpan::new(TileCoord::new(29, 20), TileCoord::new(34, 20)).unwrap();
    world.place_finished_bridge(span).unwrap();
    world.prepare_navigation(&|| false).unwrap();
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 180, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(bridges(&world), 1);
    assert_eq!(world.counters()["army_bridges"], 0);
}

#[test]
fn the_shortest_walk_over_two_rivers_can_require_a_diagonal_first_span() {
    let world = rivers_sized(true, &[28..31, 38..41], 100, None, 3_840);
    let (world, _, _) = army(world, 2);
    // Only the diagonal keeps the whole march on the direct line.
    assert_eq!(
        world.first_span(ME, TileCoord::new(24, 12), TileCoord::new(44, 32)),
        Some((TileCoord::new(27, 15), TileCoord::new(31, 19)))
    );
}

#[test]
fn the_formation_heads_for_the_first_bank_before_trying_the_distant_goal() {
    let world = rivers_sized(true, &[28..31, 38..41], 100, None, 3_840);
    let (mut world, general, _) = army(world, 2);
    let goal = at(52, 20);
    march(&mut world, general, goal);
    assert!(until(&mut world, 5, |w| w.economy.generals.armies
        [&general]
        .routed
        .is_some()));
    let army = &world.economy.generals.armies[&general];
    assert_eq!(army.destination, Some(goal));
    assert!((23..=27).contains(&army.routed.unwrap().tile_floor().x));
}

#[test]
fn the_engineers_save_a_long_walk_round_the_end_of_a_river() {
    // One tile of water across, with open ground around both ends.
    let (mut world, general, soldiers) = army(river_lane(false, 3..56, 100, Some(30)), 2);
    let goal = at(48, 14);
    let bucket = aoe_map::LandBucket::for_radius(UnitKind::General.collision_radius()).unwrap();
    assert_eq!(
        world.land_reachable(ME, bucket, TileCoord::new(18, 14), goal.tile_floor()),
        Ok(true)
    );
    march(&mut world, general, goal);
    assert!(until(&mut world, 180, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(bridges(&world), 1);
}

#[test]
fn engineers_on_source_river_take_the_whole_mixed_formation_across() {
    // The recording uses this same setup on source pages. Here the typed
    // river runs all the way across the fixture, with no land route around.
    let mut world = crate::game_world::terrain_fixtures::build("army-river-sealed").world;
    world.place_town_center(ME, TileCoord::new(14, 14)).unwrap();
    world.prepare_navigation(&|| false).unwrap();
    let (general, span, goal) = world.prepare_general_river_demo(3).unwrap();
    advance(&mut world, 24);
    march(&mut world, general, goal);
    assert!(
        until(&mut world, 90, |w| crossing(w, general)
            == Some(Crossing::Laying)),
        "{:?}",
        world.general_status(general)
    );
    let members: Vec<_> = world.economy.generals.armies[&general]
        .members
        .iter()
        .copied()
        .collect();
    assert_eq!(members.len(), 100);
    assert_eq!(across(&world, &members, span.to.x), 0);
    assert!(
        until(&mut world, 300, |w| across(w, &members, span.to.x + 1)
            == 100),
        "{:?}",
        world.general_status(general)
    );
    assert_eq!(bridges(&world), 1);
}

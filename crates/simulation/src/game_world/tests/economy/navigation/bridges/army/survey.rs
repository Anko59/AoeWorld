//! Pick the first crossing before the formation sets off.
use super::*;

#[test]
fn an_ai_army_uses_the_standing_bridge_without_an_engineer() {
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 0);
    world.set_human_seats(&[PlayerId(1)]);
    let span = aoe_core::BridgeSpan::new(TileCoord::new(29, 20), TileCoord::new(34, 20)).unwrap();
    world.place_finished_bridge(span).unwrap();
    world.prepare_navigation(&|| false).unwrap();
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 180, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(bridges(&world), 1);
    assert_eq!(world.counters()["army_bridges"], 0);
}

#[test]
fn the_shortest_walk_over_two_rivers_can_require_a_diagonal_first_span() {
    let world = rivers_sized(true, &[28..31, 38..41], 100, None, 3_840);
    let (mut world, _, _) = army(world, 2);
    // Only the diagonal keeps the whole march on the direct line.
    assert_eq!(
        world.first_span(ME, TileCoord::new(24, 12), TileCoord::new(44, 32)),
        Some((TileCoord::new(27, 15), TileCoord::new(31, 19)))
    );
}

#[test]
fn the_formation_heads_for_the_first_bank_before_trying_the_distant_goal() {
    let world = rivers_sized(true, &[28..31, 38..41], 100, None, 3_840);
    let (mut world, captain, _) = army(world, 2);
    let goal = at(52, 20);
    march(&mut world, captain, goal);
    assert!(until(&mut world, 5, |w| w.economy.captains.armies
        [&captain]
        .routed
        .is_some()));
    let army = &world.economy.captains.armies[&captain];
    assert_eq!(army.destination, Some(goal));
    assert!((23..=27).contains(&army.routed.unwrap().tile_floor().x));
}

#[test]
fn the_engineers_save_a_long_walk_round_the_end_of_a_river() {
    // One tile of water across, with open ground around both ends.
    let (mut world, captain, soldiers) = army(river_lane(false, 3..56, 100, Some(30)), 2);
    let goal = at(48, 14);
    let bucket = aoe_map::LandBucket::for_radius(UnitKind::Captain.collision_radius()).unwrap();
    assert_eq!(
        world.land_reachable(ME, bucket, TileCoord::new(18, 14), goal.tile_floor()),
        Ok(true)
    );
    march(&mut world, captain, goal);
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
    let (captain, span, goal) = world.prepare_captain_river_demo(true).unwrap();
    advance(&mut world, 24);
    march(&mut world, captain, goal);
    assert!(
        until(&mut world, 90, |w| crossing(w, captain)
            == Some(Crossing::Laying)),
        "{:?}",
        world.captain_status(captain)
    );
    let members: Vec<_> = world.economy.captains.armies[&captain]
        .members
        .iter()
        .copied()
        .collect();
    assert_eq!(members.len(), 101);
    assert_eq!(engineers(&world).len(), 1);
    assert_eq!(
        world
            .captain_status(captain)
            .unwrap()
            .counts
            .iter()
            .sum::<u16>(),
        100
    );
    assert_eq!(across(&world, &members, span.to.x), 0);
    assert!(
        until(&mut world, 300, |w| across(w, &members, span.to.x + 1)
            == 101),
        "{:?}",
        world.captain_status(captain)
    );
    assert_eq!(bridges(&world), 1);
}

#[test]
fn an_oblique_bridge_keeps_the_whole_walk_short() {
    let (mut world, _, _) = army(river_width(true, 30..33), 2);
    assert_eq!(
        world.first_span(ME, TileCoord::new(29, 20), TileCoord::new(33, 22)),
        Some((TileCoord::new(29, 20), TileCoord::new(33, 22)))
    );
}

#[test]
fn the_selected_engineer_gets_the_only_place_on_a_repeated_order() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 0);
    let goal = at(26, 20);
    march(&mut world, captain, goal);
    assert!(until(&mut world, 5, |w| w.economy.captains.armies
        [&captain]
        .routed
        .is_some()));
    let spare = world
        .spawn_kind(ME, UnitKind::Engineer, at(14, 20))
        .unwrap();
    let chosen = world
        .spawn_kind(ME, UnitKind::Engineer, at(13, 26))
        .unwrap();
    world.captain_player_order(ME, &[chosen], None);
    world
        .issue_player_formation_move(
            ME,
            &[chosen, captain],
            aoe_core::Formation::Line,
            goal,
            false,
            false,
        )
        .unwrap();
    assert_eq!(world.captain_controller(chosen), Some(captain));
    assert_eq!(world.captain_controller(spare), None);
    assert!(until(&mut world, 60, |w| w
        .unit(chosen)
        .unwrap()
        .position
        .tile_floor()
        .x
        > 16));
}

#[test]
fn an_unaffordable_shortcut_does_not_stop_a_reachable_march() {
    let (mut world, captain, soldiers) = army(river_lane(false, 3..56, 100, Some(30)), 2);
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 0;
    march(&mut world, captain, at(48, 14));
    assert!(until(&mut world, 240, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(bridges(&world), 0);
    assert_eq!(crossing(&world, captain), None);
}

#[test]
fn retargeting_beyond_the_river_keeps_the_paid_foundation() {
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 1);
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 60, |w| crossing(w, captain)
        == Some(Crossing::Laying)));
    march(&mut world, captain, at(48, 24));
    assert!(until(&mut world, 240, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(world.counters()["army_bridges"], 1);
}

#[test]
fn a_short_detour_round_a_pond_costs_no_bridge() {
    let (mut world, captain, soldiers) = army(river_lane(false, 13..16, 100, Some(30)), 2);
    march(&mut world, captain, at(48, 14));
    assert!(until(&mut world, 180, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(world.counters()["army_bridges"], 0);
}

#[test]
fn the_survey_stops_at_its_work_limit_over_wide_water() {
    let (mut world, _, _) = army(river_width(true, 23..60), 1);
    let _ = world.first_span(ME, TileCoord::new(22, 20), TileCoord::new(61, 20));
    assert!((1..=65_536 + 128).contains(&world.counters()["army_survey_work"]));
}

#[test]
fn the_water_check_follows_a_long_march_in_either_direction() {
    let mut world = river_fixture::river_sized(true, 30..33, 100, None, 7_680);
    fixture::survey(&mut world, ME, TileCoord::new(62, 30), 20);
    let west = TileCoord::new(18, 30);
    let east = TileCoord::new(100, 30);
    assert!(world.water_ahead(ME, west, east));
    assert!(world.water_ahead(ME, east, west));
}

#[test]
fn selecting_the_builder_with_his_captain_preserves_the_build_order() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 1);
    let builder = engineers(&world)[0];
    let castle = world
        .issue_build(
            ME,
            &[builder],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    world.captain_player_order(ME, &[builder], None);
    assert!(world.economy.builders.contains_key(&builder));
    world
        .issue_player_formation_move(
            ME,
            &[captain, builder],
            aoe_core::Formation::Line,
            at(26, 20),
            false,
            false,
        )
        .unwrap();
    assert_eq!(world.economy.builders[&builder].building, castle);
    assert_eq!(world.captain_controller(builder), None);
    assert!(until(&mut world, 300, |w| w
        .building(castle)
        .is_some_and(|b| b.is_complete())));
    assert!(until(&mut world, 10, |w| w.captain_controller(builder)
        == Some(captain)));
    assert!(world.unit(captain).unwrap().position.tile_floor().x > 20);
}

#[test]
fn stopping_or_moving_the_captain_alone_keeps_a_castle_builder_at_work() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 1);
    let builder = engineers(&world)[0];
    assert_eq!(world.captain_controller(builder), Some(captain));
    let castle = world
        .issue_build(
            ME,
            &[builder],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    world.issue_stop(ME, captain).unwrap();
    assert_eq!(world.economy.builders[&builder].building, castle);
    world.issue_captain_move(ME, captain, at(25, 16)).unwrap();
    assert_eq!(world.economy.builders[&builder].building, castle);
}

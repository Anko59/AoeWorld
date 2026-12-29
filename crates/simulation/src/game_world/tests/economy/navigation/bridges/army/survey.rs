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

#[test]
fn an_oblique_bridge_keeps_the_whole_walk_short() {
    let (mut world, _, _) = army(river_width(true, 30..33), 2);
    assert_eq!(
        world.first_span(ME, TileCoord::new(29, 20), TileCoord::new(33, 22)),
        Some((TileCoord::new(29, 20), TileCoord::new(33, 22)))
    );
}

#[test]
fn the_selected_engineer_gets_the_last_place_on_a_repeated_order() {
    let (mut world, general, _) = army(river_width(true, 30..34), 9);
    let goal = at(26, 20);
    march(&mut world, general, goal);
    assert!(until(&mut world, 5, |w| w.economy.generals.armies
        [&general]
        .routed
        .is_some()));
    let spare = world
        .spawn_kind(ME, UnitKind::Engineer, at(14, 20))
        .unwrap();
    let chosen = world
        .spawn_kind(ME, UnitKind::Engineer, at(13, 26))
        .unwrap();
    world.general_player_order(ME, &[chosen], None);
    world
        .issue_player_formation_move(
            ME,
            &[chosen, general],
            aoe_core::Formation::Line,
            goal,
            false,
            false,
        )
        .unwrap();
    assert_eq!(world.general_controller(chosen), Some(general));
    assert_eq!(world.general_controller(spare), None);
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
    let (mut world, general, soldiers) = army(river_lane(false, 3..56, 100, Some(30)), 2);
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 0;
    march(&mut world, general, at(48, 14));
    assert!(until(&mut world, 240, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(bridges(&world), 0);
    assert_eq!(crossing(&world, general), None);
}

#[test]
fn retargeting_beyond_the_river_keeps_the_paid_foundation() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 1);
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 60, |w| crossing(w, general)
        == Some(Crossing::Laying)));
    march(&mut world, general, at(48, 24));
    assert!(until(&mut world, 240, |w| across(w, &soldiers, 40) == 6));
    assert_eq!(world.counters()["army_bridges"], 1);
}

#[test]
fn a_short_detour_round_a_pond_costs_no_bridge() {
    let (mut world, general, soldiers) = army(river_lane(false, 13..16, 100, Some(30)), 2);
    march(&mut world, general, at(48, 14));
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
fn selecting_the_builder_with_his_general_replaces_the_build_order() {
    let (mut world, general, _) = army(river_width(true, 30..34), 1);
    let builder = engineers(&world)[0];
    world
        .issue_build(
            ME,
            &[builder],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    assert!(world.economy.builders.contains_key(&builder));
    world
        .issue_player_formation_move(
            ME,
            &[general, builder],
            aoe_core::Formation::Line,
            at(26, 20),
            false,
            false,
        )
        .unwrap();
    assert!(!world.economy.builders.contains_key(&builder));
    assert_eq!(world.general_controller(builder), Some(general));
    assert!(until(&mut world, 60, |w| w
        .unit(builder)
        .unwrap()
        .position
        .tile_floor()
        .x
        > 20));
}

#[test]
fn stopping_or_moving_the_general_alone_keeps_a_castle_builder_at_work() {
    let (mut world, general, _) = army(river_width(true, 30..34), 1);
    let builder = engineers(&world)[0];
    assert_eq!(world.general_controller(builder), Some(general));
    let castle = world
        .issue_build(
            ME,
            &[builder],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    world.issue_stop(ME, general).unwrap();
    assert_eq!(world.economy.builders[&builder].building, castle);
    world.issue_general_move(ME, general, at(25, 16)).unwrap();
    assert_eq!(world.economy.builders[&builder].building, castle);
}

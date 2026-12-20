use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

#[test]
fn a_unit_carrying_resources_contributes_to_gathering_activity() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let worker = world
        .spawn_kind(
            PlayerId(0),
            UnitKind::Villager,
            WorldPosition::from_tile_center(TileCoord::new(110, 100)).unwrap(),
        )
        .unwrap();
    let mut unit = world.unit(worker).unwrap();
    let gathering = {
        unit.task = UnitTask::Gathering;
        unit_activity(&unit)
    };
    unit.task = UnitTask::Carrying;
    assert_eq!(unit_activity(&unit), gathering);
}

#[test]
fn the_match_summary_shows_closeness_and_the_decided_result() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(13)).unwrap()).unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(64, 64)).unwrap();
    let unit = world.spawn_villager(PlayerId(0), at).unwrap();
    let seat = |player: u16| SlotInfo {
        player: PlayerId(player),
        primary_unit_id: unit,
        human: false,
        token: aoe_protocol::ResumeToken([0; 24]),
    };
    let state = match_state(&world, &[seat(0), seat(1)], 10);
    let closeness: Vec<f64> = state["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|player| player["closeness"].as_f64().unwrap())
        .collect();
    assert_eq!(
        closeness,
        vec![1.0, 0.0],
        "the winner 1, the eliminated seat 0"
    );
    assert_eq!(state["result"]["winners"], serde_json::json!([0]));
    assert!(state["result"]["condition"].is_string());
}

#[test]
fn a_reversing_march_shows_in_its_seat_only_and_per_game_minute() {
    let at = |x: i32| WorldPosition::from_tile_center(TileCoord::new(x, 10)).unwrap();
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    let (walker, other) = (PlayerId(2), PlayerId(1));
    let soldier = world.spawn_kind(walker, UnitKind::Militia, at(10)).unwrap();
    let villager = world.spawn_villager(other, at(80)).unwrap();
    world.issue_move(soldier, at(40)).unwrap();
    for _ in 0..500 {
        world.advance();
        if world.unit(soldier).unwrap().position.tile_floor().x == 20 {
            break;
        }
    }
    // Back past the middle of the march it has covered, twice: one reversal.
    for _ in 0..2 {
        world.issue_move(soldier, at(14)).unwrap();
    }
    let seat = |player, primary_unit_id| SlotInfo {
        player,
        primary_unit_id,
        human: false,
        token: aoe_protocol::ResumeToken([0; 24]),
    };
    let seats = [seat(walker, soldier), seat(other, villager)];
    let state = match_state(&world, &seats, world.config().tick_hz);
    let waste = |player: u16| {
        let players = state["players"].as_array().unwrap();
        let seat = players.iter().find(|p| p["id"] == player).unwrap();
        seat["waste"].clone()
    };
    assert_eq!(waste(2)["march_reversals"], 1);
    assert_eq!(waste(1)["march_reversals"], 0);
    let minutes = waste(2)["minutes"].as_f64().unwrap();
    assert!(minutes > 0.0);
    let per_minute = waste(2)["per_minute"]["march_reversals"].as_f64().unwrap();
    assert!((per_minute - 1.0 / minutes).abs() < 1e-9);
    assert_eq!(
        waste(1)["per_minute"]["march_reversals"].as_f64(),
        Some(0.0)
    );
    for key in ["armies_spent", "route_searches", "route_work"] {
        assert!(waste(2)[key].is_u64(), "{key}");
    }
}

#[test]
fn a_loaded_game_rates_its_figures_over_the_minutes_since_the_load() {
    let at = |x: i32| WorldPosition::from_tile_center(TileCoord::new(x, 10)).unwrap();
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    let villager = world.spawn_villager(PlayerId(1), at(10)).unwrap();
    let hz = world.config().tick_hz;
    for _ in 0..u64::from(hz) * 120 {
        world.advance();
    }
    let save = world.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(WorldConfig::default()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(loaded.waste_observed_since(), loaded.tick());
    for _ in 0..u64::from(hz) * 60 {
        loaded.advance();
    }
    let seats = [SlotInfo {
        player: PlayerId(1),
        primary_unit_id: villager,
        human: false,
        token: aoe_protocol::ResumeToken([0; 24]),
    }];
    let state = match_state(&loaded, &seats, hz);
    let players = state["players"].as_array().unwrap();
    let seat = players.iter().find(|p| p["id"] == 1).unwrap();
    // Three minutes of game clock, one of them since the counters restarted.
    let minutes = seat["waste"]["minutes"].as_f64().unwrap();
    assert!((minutes - 1.0).abs() < 1e-9, "{minutes}");
}

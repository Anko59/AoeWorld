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

#[test]
fn a_closed_file_and_its_wounded_soldier_count_in_the_table_and_result() {
    let player = PlayerId(0);
    let config = WorldConfig::new(128, 128, Seed(13)).unwrap();
    let mut source = GameWorld::new(config).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 64)).unwrap();
    let head = source.spawn_militia(player, at(64)).unwrap();
    let follower = source.spawn_militia(player, at(65)).unwrap();
    let mut save = source.snapshot([0; 32]).unwrap();
    save.units.retain(|record| record.unit.id == head);
    let hp = save.units[0].unit.max_hp;
    save.units[0].management = Some(
        serde_json::from_value(json!({
            "Ranks":{"size":10,"soldiers":[{"id":follower,"wounds":7,"dx":540,"dy":0}]}
        }))
        .unwrap(),
    );
    let mut world = GameWorld::new(config).unwrap();
    world.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    let seats = [SlotInfo {
        player,
        primary_unit_id: head,
        human: true,
        token: aoe_protocol::ResumeToken([0; 24]),
    }];
    let mut power = Vec::new();
    for deploy in [false, true] {
        if deploy {
            world.set_human_views(&[aoe_simulation::HumanView {
                player,
                region: aoe_core::TileRect::from_xywh(50, 50, 30, 30),
                unit_zoom: true,
            }]);
        }
        assert_eq!(world.units().len(), if deploy { 2 } else { 1 });
        assert_eq!(
            world.field_units().find(|u| u.id == follower).unwrap().hp,
            hp - 7
        );
        let summary = match_state(&world, &seats, config.tick_hz);
        let row = &summary["players"][0];
        assert_eq!(row["population"], 2);
        assert_eq!(row["army"]["size"], 2);
        assert_eq!(row["units"]["Militia"], 2);
        let second = player_state(&world, player, 1, 1);
        assert_eq!(second["total"], 2);
        assert_eq!(second["entities"][0]["id"], follower.0);
        let mut log = result::ResultLog::new(config.tick_hz, vec![player]);
        log.observe(&world);
        let sample = log.finish();
        let seat = &sample.series[0].seats[0];
        assert_eq!(seat.census["Militia"], 2);
        power.push(seat.features["military"]);
        assert_eq!(result::progress(&world, &[player])[0].1[4], 2);
    }
    assert!(power[0] > 0.);
    assert_eq!(power[0], power[1]);
}

#[test]
fn the_summary_uses_command_keys_for_units_and_buildings() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(13)).unwrap()).unwrap();
    let player = PlayerId(0);
    world
        .place_town_center(player, TileCoord::new(20, 20))
        .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(64, 64)).unwrap();
    let scout = world.spawn_kind(player, UnitKind::Scout, at).unwrap();
    let slot = SlotInfo {
        player,
        primary_unit_id: scout,
        human: true,
        token: aoe_protocol::ResumeToken([0; 24]),
    };
    let summary = match_state(&world, &[slot], 10);
    let seat = &summary["players"][0];
    assert_eq!(seat["units"]["Scout"], 1);
    assert_eq!(seat["buildings"]["TownCenter"], 1);
}

#[test]
fn admin_sees_the_seated_king_without_charging_housing() {
    let (world, _) = GameWorld::default_with_village(Seed(13));
    let state = match_state(&world, &[], world.config().tick_hz);
    let player = &state["players"][0];
    let (king, home) = world.king(PlayerId(0)).unwrap();
    assert_eq!(player["crown"]["Seated"]["king"], king.0);
    assert_eq!(player["crown"]["Seated"]["capital"], home.unwrap().0);
    assert_eq!(
        player["population"],
        world.player_economy(PlayerId(0)).unwrap().population_used
    );
    assert_eq!(state["conquests"], json!([]));
}

#[test]
fn the_overseer_gets_a_map_point_and_both_realms_for_each_outcome() {
    use aoe_core::{ConquestEvent, ConquestKind::*, EntityId};
    for (kind, label) in [
        (SeatCaptured, "seat"),
        (ManagerKilled, "manager"),
        (KingKilled, "king"),
        (KingdomTaken, "kingdom"),
    ] {
        let event = ConquestEvent {
            tick: 20,
            kind,
            winner: PlayerId(3),
            loser: PlayerId(5),
            entity: EntityId(76),
            attacker: Some(EntityId(54)),
            at: TileCoord::new(41, 52),
        };
        assert_eq!(
            conquest(&event),
            json!({"tick":20, "kind":label, "id":5, "by":3, "entity":76, "attacker":54,"x":41,"y":52})
        );
    }
}

#[test]
fn a_unit_only_its_civilisation_has_is_told_by_its_own_name() {
    use aoe_simulation::{
        Age,
        civilisation::{CivilisationRules, ImportedUnit},
    };
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(13)).unwrap()).unwrap();
    let (player, kind) = (PlayerId(0), UnitKind::from_imported_land(319).unwrap());
    let mut combat = *aoe_simulation::unit_combat(UnitKind::Militia);
    combat.kind = kind;
    let mut rules = CivilisationRules::new(1);
    rules.add_imported_unit(ImportedUnit {
        native_id: 3200,
        name: "Armoured guard".into(),
        age: Age::Castle,
        combat,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0, 100],
        death_millis: None,
        stat_effects: vec![],
        unit_class: 6,
    });
    world.set_civilisation_rules(player, rules).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 64)).unwrap();
    world.spawn_kind(player, kind, at(64)).unwrap();
    world.spawn_kind(player, UnitKind::Militia, at(68)).unwrap();
    let state = match_state(&world, &[], 10);
    assert_eq!(
        state["players"][0]["unit_names"],
        json!({ kind.actor_key(): "Armoured guard" })
    );
}

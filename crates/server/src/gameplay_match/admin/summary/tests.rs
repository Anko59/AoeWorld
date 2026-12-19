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

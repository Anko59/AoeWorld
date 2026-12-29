use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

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

use super::features::read;
use super::{Condition, SCHEMA, evaluate};
use crate::gameplay_match::{HeadlessMatch, HeadlessPlan};
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, UnitKind};

#[tokio::test]
async fn a_short_game_plays_to_a_record_that_repeats_for_the_same_seed() {
    let directory = tempfile::tempdir().expect("directory");
    let hash = HeadlessMatch::store_square_package(directory.path(), 128, 3).expect("package");
    let plan = HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: hash,
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: None,
    };
    let mut records = Vec::new();
    for _ in 0..2 {
        let game = HeadlessMatch::start(&plan).await.expect("match");
        records.push(
            game.play_to_result(300, 100, 300, 300, std::time::Duration::from_secs(2))
                .await
                .unwrap(),
        );
    }
    assert_eq!(
        records[0], records[1],
        "the same seed gives the same record"
    );
    let record = &records[0];
    assert_eq!(record.schema, SCHEMA);
    assert_eq!(record.condition, Condition::TickCap);
    assert_eq!(record.ended_at_tick, 300);
    assert!(
        record.series.len() >= 2,
        "a sample at the start and the end"
    );
    let first = &record.series[0];
    assert_eq!(first.seats.len(), 2);
    assert!(first.seats.iter().all(|seat| seat.alive));
    let line = serde_json::to_string(record).expect("json");
    assert!(line.contains("\"elimination_order\""), "{line}");
}

#[test]
fn a_staged_match_with_one_seat_left_is_decided_for_it() {
    let mut world =
        GameWorld::new(WorldConfig::new(128, 128, Seed(13)).expect("config")).expect("world");
    let at = WorldPosition::from_tile_center(TileCoord::new(64, 64)).expect("tile");
    world.spawn_villager(PlayerId(0), at).expect("villager");
    let evaluation = evaluate(&world, &[PlayerId(0), PlayerId(1)], 10);
    assert_eq!(
        evaluation.decided,
        Some((Condition::LastStanding, vec![PlayerId(0)]))
    );
    assert_eq!(evaluation.closeness, vec![1.0, 0.0]);
}

#[test]
fn the_result_uses_seat_prices_and_the_same_identities_as_the_kill_ledger() {
    use aoe_simulation::{
        Age, BuildingKind,
        civilisation::{CivilisationRules, ImportedUnit, TrainingSite},
    };
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(13)).unwrap()).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    let kind = UnitKind::from_imported_land(319).unwrap();
    let mut combat = *aoe_simulation::unit_combat(UnitKind::Militia);
    let mut training = combat.training.unwrap();
    training.cost = Default::default();
    training.cost.gold = 81;
    combat.training = Some(training);
    rules.set_unit(combat);
    combat.kind = kind;
    training.cost.wood = 17;
    combat.training = Some(training);
    rules.add_imported_unit(ImportedUnit {
        native_id: 3200,
        name: "Armoured guard".into(),
        age: Age::Castle,
        combat,
        training_sites: vec![TrainingSite {
            building: BuildingKind::Castle,
            seconds: training.seconds,
            required: None,
        }],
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
    world.spawn_kind(player, kind, at(66)).unwrap();
    world.spawn_kind(player, UnitKind::Militia, at(68)).unwrap();
    let seat = read(&world, &[player], 10)[0];
    assert!(seat.alive);
    assert_eq!(seat.features.military, 81.0 + 2.0 * 98.0);
    let census = super::features::census(&world, &[player]);
    assert_eq!(census[0].get(&kind.actor_key()), Some(&2));
    assert_eq!(census[0].get("Militia"), Some(&1));
}

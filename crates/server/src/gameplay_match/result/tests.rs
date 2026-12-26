use super::closeness::{Outcome, closeness, parse, weights};
use super::features::{FEATURES, Features, Seat, keeps_alive, read};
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

fn seat(player: u16, alive: bool, features: Features) -> Seat {
    Seat {
        player: PlayerId(player),
        alive,
        features,
    }
}

fn equal() -> [f64; FEATURES.len()] {
    [1.0; FEATURES.len()]
}

#[test]
fn the_shipped_weights_name_every_feature_once_and_are_plain_equal() {
    let shipped = weights().expect("the data file parses");
    assert!(shipped.iter().all(|weight| *weight == 1.0));
    assert_eq!(*shipped, equal());
}

#[test]
fn weights_must_name_every_feature_and_no_other() {
    let all = r#"{"military":1,"workers":1,"income":1,"banked":1,"territory":1,"age":1,"techs":1,"kills":1,"losses":1,"countdown":1}"#;
    assert!(parse(all).is_ok());
    let missing = r#"{"military":1,"workers":1}"#;
    assert!(parse(missing).unwrap_err().contains("no weight for income"));
    let unknown = r#"{"military":1,"workers":1,"income":1,"banked":1,"territory":1,"age":1,"techs":1,"kills":1,"losses":1,"countdown":1,"luck":1}"#;
    assert!(parse(unknown).unwrap_err().contains("unknown feature luck"));
    let negative = r#"{"military":-1,"workers":1,"income":1,"banked":1,"territory":1,"age":1,"techs":1,"kills":1,"losses":1,"countdown":1}"#;
    assert!(parse(negative).is_err());
    let zero = r#"{"military":0,"workers":0,"income":0,"banked":0,"territory":0,"age":0,"techs":0,"kills":0,"losses":0,"countdown":0}"#;
    assert!(parse(zero).unwrap_err().contains("every weight is zero"));
}

#[test]
fn a_winner_scores_exactly_one_and_an_eliminated_seat_exactly_zero() {
    let weights = equal();
    let weak = Features {
        military: 1.0,
        ..Features::default()
    };
    let strong = Features {
        military: 9.0,
        ..Features::default()
    };
    let seats = [
        seat(0, true, weak),
        seat(1, true, strong),
        seat(2, false, strong),
    ];
    // Without an outcome the features decide: the weak seat is below one, the eliminated seat is zero.
    let plain = closeness(&seats, &weights, Outcome::default());
    assert!(plain[0] > 0.0 && plain[0] < 1.0);
    assert_eq!(plain[2], 0.0);
    let decided = closeness(
        &seats,
        &weights,
        Outcome {
            winners: vec![PlayerId(0)],
        },
    );
    assert_eq!(decided[0], 1.0, "the winner is exactly one");
    assert_eq!(decided[2], 0.0, "an eliminated seat is exactly zero");
}

#[test]
fn shares_are_taken_among_the_living_seats_only() {
    let weights = equal();
    let living = Features {
        military: 3.0,
        ..Features::default()
    };
    let dead = Features {
        military: 100.0,
        ..Features::default()
    };
    // The eliminated seat's 100 is not in any sum. Among the two living seats the military
    // share is 1 and 0; every other share is one half; losses (none) score full; countdown 0.
    // Seat 0: (1 + 7 * 0.5 + 1 + 0) / 10 = 0.55. Seat 1: (0 + 7 * 0.5 + 1 + 0) / 10 = 0.45.
    let scores = closeness(
        &[
            seat(0, true, living),
            seat(1, true, Features::default()),
            seat(2, false, dead),
        ],
        &weights,
        Outcome::default(),
    );
    assert!((scores[0] - 0.55).abs() < 1e-12, "{scores:?}");
    assert!((scores[1] - 0.45).abs() < 1e-12, "{scores:?}");
    assert_eq!(scores[2], 0.0);
}

#[test]
fn more_losses_is_worse_and_no_losses_is_full_marks() {
    let weights = equal();
    let none = [
        seat(0, true, Features::default()),
        seat(1, true, Features::default()),
    ];
    let lost = [
        seat(
            0,
            true,
            Features {
                losses: 4.0,
                ..Features::default()
            },
        ),
        seat(1, true, Features::default()),
    ];
    let quiet = closeness(&none, &weights, Outcome::default());
    let bloody = closeness(&lost, &weights, Outcome::default());
    assert!(bloody[0] < bloody[1]);
    assert!(quiet[0] > bloody[0]);
}

#[test]
fn the_relic_holder_scores_its_countdown_fraction() {
    let weights = equal();
    let holding = Features {
        countdown: 0.5,
        ..Features::default()
    };
    let scores = closeness(
        &[seat(0, true, holding), seat(1, true, Features::default())],
        &weights,
        Outcome::default(),
    );
    assert!(scores[0] > scores[1]);
}

#[test]
fn features_read_a_staged_world() {
    let mut world =
        GameWorld::new(WorldConfig::new(128, 128, Seed(13)).expect("config")).expect("world");
    let player = PlayerId(0);
    let at = |x: i32| WorldPosition::from_tile_center(TileCoord::new(x, 64)).expect("tile");
    world.spawn_villager(player, at(64)).expect("villager");
    world
        .spawn_kind(player, UnitKind::Scout, at(66))
        .expect("scout");
    let seats = read(&world, &[player, PlayerId(1)], 10);
    let mine = seats[0];
    assert!(mine.alive, "a seat with units is alive");
    assert!(!seats[1].alive, "a seat with nothing is eliminated");
    assert_eq!(
        mine.features.workers, 0.0,
        "an idle villager is not at work"
    );
    assert!(
        mine.features.military > 0.0,
        "a scout at full health has a price"
    );
    assert_eq!(mine.features.kills, 0.0);
    assert_eq!(mine.features.countdown, 0.0, "nobody holds the relics");
    assert_eq!(mine.features.territory, 0.0, "no Town Center is standing");
    assert_eq!(seats[1].features, Features::default());
}

#[test]
fn only_seats_that_can_still_act_are_living() {
    // The idle check of `play_to_result` asks only these seats (F15).
    let mut world =
        GameWorld::new(WorldConfig::new(128, 128, Seed(13)).expect("config")).expect("world");
    let at = WorldPosition::from_tile_center(TileCoord::new(64, 64)).expect("tile");
    world.spawn_villager(PlayerId(1), at).expect("villager");
    // A lone Scout can neither build nor train: its realm is out.
    let away = WorldPosition::from_tile_center(TileCoord::new(40, 40)).expect("tile");
    world
        .spawn_kind(PlayerId(2), UnitKind::Scout, away)
        .expect("scout");
    let players = [PlayerId(0), PlayerId(1), PlayerId(2)];
    assert_eq!(super::living(&world, &players, 10), vec![PlayerId(1)]);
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
fn an_office_holder_alone_does_not_keep_a_realm_in_the_game() {
    for kind in [
        UnitKind::Merchant,
        UnitKind::Governor,
        UnitKind::Marshal,
        UnitKind::Scout,
    ] {
        assert!(!keeps_alive(kind), "{kind:?}");
    }
    for kind in [
        UnitKind::Villager,
        UnitKind::Engineer,
        UnitKind::Militia,
        UnitKind::General,
    ] {
        assert!(keeps_alive(kind), "{kind:?}");
    }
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

use super::{SaveCard, check_archive, field, is_source};
use aoe_core::{EntityId, PlayerId, Seed, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, TradeRecord, UnitKind, WORLD_SNAPSHOT_VERSION, WorldSnapshot};
use ciborium::value::Value;
use std::fs;

fn encode(world: &WorldSnapshot) -> Vec<u8> {
    postcard::to_allocvec(&(62u16, Vec::<u8>::new(), world, None::<u8>)).unwrap()
}

/// The first byte that `change` alters in the save of `world`.
fn place(world: &WorldSnapshot, change: impl Fn(&mut WorldSnapshot)) -> usize {
    let mut other = world.clone();
    change(&mut other);
    let (bytes, other) = (encode(world), encode(&other));
    bytes.iter().zip(&other).position(|(a, b)| a != b).unwrap()
}

/// An empty list occupies the same slot in both herd and range saves.
fn without_ranges(world: &WorldSnapshot) -> WorldSnapshot {
    let mut named = Value::serialized(world).unwrap();
    *field(&mut named, "wildlife_ranges").unwrap() = Value::Array(Vec::new());
    named.deserialized().unwrap()
}

/// Write a fixture without the fields its version lacked. Before 89 we
/// also have to remove fields from individual players, buildings and units,
/// so those fixtures have at most one unit and no villages.
fn encode_as_then(world: &WorldSnapshot) -> Vec<u8> {
    if world.version < 89 {
        assert!(world.players.is_empty() && world.buildings.is_empty() && world.units.len() < 2);
    }
    let mut empty = world.clone();
    if empty.version < 89 {
        empty.trades.clear();
    }
    let mut bytes = fields::with_guards_since_114(&empty);
    // The dead animals, the traders, the freed soldiers, the six lists of
    // workers and patrols and the trips of transports follow each other.
    let freed = place(&empty, |w| w.vassal_released.push(EntityId(1)));
    let mut later = Vec::new();
    if empty.version < 98 {
        // Four empty intelligence lists after the transport trips.
        later.extend(freed + 8..=freed + 11);
        if empty.version >= 91 {
            // Patrols follow the two lists of people taken from offices.
            later.push(freed + 3);
        }
    }
    if empty.version < 92 {
        later.push(freed + 7);
    }
    if empty.version < 91 {
        later.extend(freed + 1..=freed + 6);
    }
    if empty.version < 89 {
        later.extend(freed - 2..=freed);
    }
    // Meetings, last hostile ticks and market recovery precede resources.
    let resources = place(&empty, |w| {
        w.resources = Some(aoe_map::ResourceOverlay::default().snapshot([0; 32]));
    });
    // An empty waiting-army map precedes the two army-order bytes,
    // alliance offers and the three lists above. No fixture here has a Captain.
    // The empty map of sieges is one more of the zeros before them.
    for (since, back) in [(108, 8), (103, 7), (99, 3)] {
        if empty.version < since {
            later.push(resources - back);
        }
    }
    if !empty.units.is_empty() && empty.version < 89 {
        if empty.version < 88 {
            let move_to = |w: &mut WorldSnapshot| {
                w.units[0].move_to = Some(WorldPosition::new(1, 1));
            };
            later.push(place(&empty, move_to) + 1);
        }
        later.push(place(&empty, |w| {
            w.units[0].build_queue.push(EntityId(1));
        }));
    }
    // An empty district ledger precedes units: fill one to test removal.
    let units = if empty.units.is_empty() {
        assert!(empty.resources.is_none() && empty.buildings.is_empty());
        resources + 5
    } else {
        place(&empty, |w| w.units.clear())
    };
    assert_eq!(bytes[units - 1], 0);
    let sites = vec![(EntityId(7), [(Some(3_u64), [250_u64; 4]); 12])];
    let ledger = postcard::to_allocvec(&sites).unwrap();
    let later_before_units = later.iter().filter(|&&at| at < units).count();
    later.sort_unstable();
    for at in later.into_iter().rev() {
        assert_eq!(bytes.remove(at), 0);
    }
    if empty.version >= 102 {
        return bytes;
    }
    let at = units - 1 - later_before_units;
    bytes.splice(at..at, ledger);
    for i in (0..empty.players.len()).rev() {
        let population = place(&empty, |w| w.players[i].population_used ^= 1);
        bytes.drain(population - 16..population);
    }
    bytes
}

#[test]
fn found_town_keeps_the_players_authority() {
    use super::older::{Changes, Older};
    use aoe_simulation::GovernorGoal;
    use serde::Deserialize;
    let changes = Changes::since(101);
    let mut reader = postcard::Deserializer::from_bytes(&[1]);
    let goal = GovernorGoal::deserialize(Older::new(&mut reader, &changes)).unwrap();
    assert_eq!(goal, GovernorGoal::FoundTown { managed: false });
    assert_eq!(changes.added(), 1);
}

fn small_world(seed: u64) -> WorldSnapshot {
    GameWorld::new(WorldConfig::new(64, 64, Seed(seed)).unwrap())
        .unwrap()
        .snapshot([0; 32])
        .unwrap()
}

#[test]
fn export_with_history_requires_its_original_statistics_segment() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("old.save");
    let mut history = Value::Map(vec![(
        "segments".into(),
        Value::Array(vec![Value::Map(vec![(
            "id".into(),
            "prefix-sealed".into(),
        )])]),
    )]);
    assert!(check_archive(&source, &mut history).is_err());
    fs::create_dir_all(source.with_extension("statistics").join("prefix-sealed")).unwrap();
    check_archive(&source, &mut history).unwrap();
}

#[test]
fn an_older_snapshot_is_raised_to_the_current_version() {
    let mut game = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    let at = WorldPosition::new(1024, 1024);
    let cart = game.spawn_kind(PlayerId(1), UnitKind::TradeCart, at);
    let cart = cart.unwrap();
    let mut world = game.snapshot([0; 32]).unwrap();
    for version in [86, 87, 88, 89, 90, 91, 92, 97, 98, 99, 105, 113, 114, 119] {
        world.version = version;
        let converted = super::convert(&encode_as_then(&world)).unwrap();
        world.version = WORLD_SNAPSHOT_VERSION;
        // Before 89 a save did not say where the cart traded: it starts again.
        world.trades = vec![TradeRecord {
            unit: cart,
            from: cart,
            visited: false,
            to: None,
        }];
        assert_eq!(postcard::to_allocvec(&converted).unwrap(), encode(&world));
        let mut loaded = GameWorld::new(game.config()).unwrap();
        let report = loaded
            .restore_snapshot(&converted.world, [0; 32], &|| false)
            .unwrap();
        assert_eq!((report.units, report.units_lost), (1, 0));
    }
    for other in [78, 81, WORLD_SNAPSHOT_VERSION] {
        world.version = other;
        assert!(super::convert(&encode(&world)).is_err());
    }
}

#[test]
fn the_saved_envelope_decides_whether_a_save_is_converted() {
    let mut world = small_world(5);
    for (version, expected) in [
        (81, false),
        (82, true),
        (83, true),
        (86, true),
        (WORLD_SNAPSHOT_VERSION - 1, true),
        (WORLD_SNAPSHOT_VERSION, false),
    ] {
        world.version = version;
        assert_eq!(is_source(&encode(&world)), expected);
    }
    world.version = 82;
    let other_envelope = postcard::to_allocvec(&(61u16, Vec::<u8>::new(), &world, None::<u8>));
    assert!(!is_source(&other_envelope.unwrap()));
    assert!(!is_source(&[61]));
}
fn card(bytes: u64) -> SaveCard {
    SaveCard {
        id: "world".into(),
        name: "Original".into(),
        saved_at: 52,
        tick: 123,
        game_seconds: 6,
        map_hash: "ab".repeat(32),
        opponents: 0,
        units: 0,
        buildings: 0,
        bytes,
        save_ms: 52,
        ai: Vec::new(),
        civilisations: None,
    }
}

#[test]
fn unsupported_envelopes_publish_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("world.save");
    let output = dir.path().join("out");
    let mut world = small_world(9);
    world.version = 81;
    for bytes in [vec![61], encode(&world)] {
        fs::write(&source, &bytes).unwrap();
        fs::write(
            source.with_extension("json"),
            serde_json::to_vec(&card(bytes.len() as u64)).unwrap(),
        )
        .unwrap();
        let error = super::upgrade(&source, &output).unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("snapshot 82 to {}", WORLD_SNAPSHOT_VERSION - 1))
        );
        assert!(!output.exists());
    }
}

#[test]
fn converted_world_and_statistics_are_only_published_with_matching_counts() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("world.save");
    let output = dir.path().join("out");
    let archive = source.with_extension("statistics");
    fs::create_dir(&archive).unwrap();
    fs::write(archive.join("history"), b"last game's history").unwrap();
    let mut world = small_world(3);
    world.tick = 123;
    world.version = 86;
    let bytes = encode_as_then(&world);
    fs::write(&source, &bytes).unwrap();
    let listing = card(bytes.len() as u64);
    let json = serde_json::to_vec(&listing).unwrap();
    fs::write(source.with_extension("json"), &json).unwrap();
    super::validate_source(&source, &listing).unwrap();
    assert!(super::validate_source(&source, &card(0)).is_err());
    let converted = || super::convert(&bytes).unwrap();
    let mut incorrect = listing.clone();
    incorrect.units = 1;
    assert!(super::write_current(&source, &output, incorrect, converted()).is_err());
    assert!(!output.exists());
    let saved = super::write_current(&source, &output, listing, converted()).unwrap();
    let data = fs::read(&saved).unwrap();
    let (loaded, trailing) = postcard::take_from_bytes::<super::SaveFile>(&data).unwrap();
    assert!(trailing.is_empty());
    assert_eq!(loaded.version, aoe_server::SAVE_VERSION);
    world.version = WORLD_SNAPSHOT_VERSION;
    assert_eq!(loaded.world, world);
    let card: SaveCard =
        serde_json::from_slice(&fs::read(saved.with_extension("json")).unwrap()).unwrap();
    assert_eq!(card.tick, loaded.world.tick);
    assert_eq!(card.bytes, data.len() as u64);
    assert_eq!(
        fs::read(output.join("world.statistics/history")).unwrap(),
        b"last game's history"
    );
    assert!(super::write_current(&source, &output, card, converted()).is_err());
    assert_eq!(fs::read(&source).unwrap(), bytes);
    assert_eq!(fs::read(source.with_extension("json")).unwrap(), json);
}

#[test]
fn a_save_with_soldiers_in_files_matches_its_listing() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("world.save");
    let mut game = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    game.spawn_unit(PlayerId(1), WorldPosition::new(1024, 1024))
        .unwrap();
    let mut world = game.snapshot([0; 32]).unwrap();
    world.tick = 123;
    world.version = 86;
    // `Some`, the case `Ranks`, a file of 30 and two soldiers with their id,
    // wounds and place.
    let file = (1u8, 6u32, 30u16, vec![(9u32, 0u16, 1i16, 0i16); 2]);
    world.units[0].management =
        postcard::from_bytes(&postcard::to_allocvec(&file).unwrap()).unwrap();
    assert_eq!((world.units.len(), world.all_unit_count()), (1, 3));
    let bytes = encode_as_then(&world);
    fs::write(&source, &bytes).unwrap();
    // As the server lists it: every soldier counts.
    let mut listing = card(bytes.len() as u64);
    listing.units = 3;
    let json = serde_json::to_vec(&listing).unwrap();
    fs::write(source.with_extension("json"), json).unwrap();
    super::upgrade(&source, &dir.path().join("out")).unwrap();
}

mod army;
mod fields;
mod walking;
/// The shapes that changed since snapshot 82, before and after.
mod shapes {
    use serde::{Deserialize, Serialize};
    use std::collections::BTreeMap;

    #[derive(Serialize)]
    pub struct Old {
        pub kinds: Vec<u16>,
        pub rules: (u8, Vec<Option<u8>>),
        pub economy: (u64, u32),
        pub building: (u8, Option<u8>),
        pub captain: (u32, bool, Option<u8>),
        pub conquests: u8,
        pub offers: u16,
    }
    /// Named as in the save: its fields are found by this name.
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    pub struct WorldSnapshot {
        pub kinds: Vec<aoe_simulation::UnitKind>,
        pub rules: CivilisationRules,
        pub economy: PlayerEconomy,
        pub building: BuildingRecord,
        pub captain: Management,
        pub conquests: u8,
        pub camps: BTreeMap<u8, u8>,
        pub army_orders: (u32, BTreeMap<u32, u8>),
        pub offers: u16,
    }
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    pub struct CivilisationRules {
        pub id: u8,
        pub units: Vec<Option<u8>>,
    }
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    pub struct PlayerEconomy {
        pub upkeep_slow_ticks: u64,
        pub wood_remainder: u32,
        pub wood_short_seconds: u8,
        pub population_cap: u32,
    }
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    pub struct BuildingRecord {
        pub farm_reseeds: u8,
        pub rally: Option<u8>,
        pub upkeep_from: Option<u64>,
    }
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    pub enum Management {
        Steward,
        Captain {
            training: bool,
            crossing: Option<u8>,
            goal: Option<u8>,
        },
    }
}

#[test]
fn an_older_save_gets_the_new_fields_and_its_imported_units_keep_their_kind() {
    use super::older::{Changes, Older};
    use aoe_simulation::UnitKind;
    use serde::Deserialize;
    // 72 is the last built-in kind of snapshot 82; imported land units follow.
    let old = postcard::to_allocvec(&shapes::Old {
        kinds: vec![0, 72, 73, 127, 392],
        rules: (9, vec![Some(4); 73]),
        economy: (3, 200),
        building: (5, Some(7)),
        captain: (1, true, Some(7)),
        conquests: 6,
        offers: 300,
    })
    .unwrap();
    let changes = Changes::since(82);
    let mut reader = postcard::Deserializer::from_bytes(&old);
    let new = shapes::WorldSnapshot::deserialize(Older::new(&mut reader, &changes)).unwrap();
    assert!(reader.finalize().unwrap().is_empty());
    let mut units = vec![Some(4); 73];
    units.resize(UnitKind::ALL.len(), None);
    let expected = shapes::WorldSnapshot {
        kinds: vec![
            UnitKind::Villager,
            UnitKind::MasterOfCoin,
            UnitKind::from_imported_land(0).unwrap(),
            UnitKind::from_imported_land(54).unwrap(),
            UnitKind::from_imported_land(319).unwrap(),
        ],
        rules: shapes::CivilisationRules { id: 9, units },
        economy: shapes::PlayerEconomy {
            upkeep_slow_ticks: 3,
            wood_remainder: 0,
            wood_short_seconds: 0,
            population_cap: 200,
        },
        building: shapes::BuildingRecord {
            farm_reseeds: 5,
            rally: Some(7),
            upkeep_from: None,
        },
        captain: shapes::Management::Captain {
            training: true,
            crossing: None,
            goal: Some(7),
        },
        conquests: 6,
        camps: Default::default(),
        army_orders: Default::default(),
        offers: 300,
    };
    assert_eq!(new, expected);
    // One byte for each new row, one more to encode the unit at 127,
    // one for camps, two for orders, three for the wood bills and one for the crossing.
    let growth = UnitKind::ALL.len() - 73 + 8;
    let current = postcard::to_allocvec(&new).unwrap();
    assert_eq!(changes.added(), growth);
    assert_eq!(current.len(), old.len() + growth);
}

#[test]
fn an_open_army_order_keeps_its_imported_units() {
    use super::older::{Changes, Older};
    use aoe_core::ArmyLine;
    use aoe_simulation::UnitKind;
    use serde::Deserialize;
    let line = |kind| ArmyLine {
        kind,
        wanted: 40,
        trained: 3,
        queued: 5,
    };
    let old = postcard::to_allocvec(&[line(4), line(73), line(127)]).unwrap();
    let imported = |slot| line(UnitKind::from_imported_land(slot).unwrap() as u16);
    let changes = Changes::since(87);
    let mut reader = postcard::Deserializer::from_bytes(&old);
    let new = <[ArmyLine; 3]>::deserialize(Older::new(&mut reader, &changes)).unwrap();
    assert_eq!(new, [line(4), imported(0), imported(54)]);
    // The kind at 127 now needs a second byte.
    assert_eq!(changes.added(), 1);
}

#[test]
fn a_king_stays_a_king_from_snapshot_97_onward() {
    let (game, _) = GameWorld::default_with_village(Seed(7));
    let (king, Some(capital)) = game.king(PlayerId(0)).unwrap() else {
        panic!("no seated King")
    };
    let mut world = without_ranges(&game.snapshot([0; 32]).unwrap());
    for version in [97, 98, 101, 102] {
        world.version = version;
        let converted = super::convert(&encode_as_then(&world)).unwrap();
        world.version = WORLD_SNAPSHOT_VERSION;
        assert_eq!(converted.world, world);
        let mut loaded = GameWorld::new(game.config()).unwrap();
        loaded
            .restore_snapshot(&converted.world, [0; 32], &|| false)
            .unwrap();
        assert_eq!(loaded.king(PlayerId(0)), Some((king, Some(capital))));
    }
}

#[test]
fn only_spies_research_from_before_targets_were_saved_is_stopped() {
    use aoe_simulation::{ProductionEntry, ProductionKind, Tech};
    let (game, _) = GameWorld::default_with_village(Seed(7));
    let mut world = without_ranges(&game.snapshot([0; 32]).unwrap());
    let entry = |id, kind| ProductionEntry {
        id,
        kind,
        progress_ticks: 2,
        total_ticks: 10,
        paid: Default::default(),
    };
    let mut spy = entry(1, ProductionKind::Technology(Tech::Spies));
    spy.paid.gold = 137;
    let gold = world.players[0].stockpile.gold;
    let train = entry(2, ProductionKind::Unit(UnitKind::Villager));
    world.buildings[0].production_queue = vec![spy, train];
    world.version = 98;
    let current = super::convert(&encode_as_then(&world)).unwrap();
    assert_eq!(current.world.buildings[0].production_queue, [spy, train]);
    assert_eq!(current.world.players[0].stockpile.gold, gold);
    world.version = 97;
    let older = super::convert(&encode_as_then(&world)).unwrap();
    assert_eq!(older.world.buildings[0].production_queue, [train]);
    assert_eq!(older.world.players[0].stockpile.gold, gold + 137);

    world.buildings[0].production_queue.clear();
    world.players[0].researched = Tech::Loom.bit() | Tech::Spies.bit();
    let finished = super::convert(&encode_as_then(&world)).unwrap();
    assert_eq!(finished.world.players[0].researched, Tech::Loom.bit());
    assert_eq!(finished.world.players[0].stockpile.gold, gold);
}

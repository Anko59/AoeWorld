use super::{
    SaveCard, SaveFile, add_construction_paid, check_archive, check_preserved, defaults, field,
};
use aoe_core::{PlayerId, Seed, Tick, TileCoord, TileRect, WorldConfig};
use aoe_simulation::{
    BuildingKind, ConstructionState, GameWorld, RelicVictory, Stockpile, UnitKind,
    civilisation::{CivilisationRules, NativeDamage},
};
use ciborium::value::Value;
use serde::Serialize;
use std::fs;

#[derive(Serialize)]
struct LegacyBuilding {
    player: PlayerId,
    kind: BuildingKind,
    state: ConstructionState,
    footprint: TileRect,
    id: u32,
}

#[test]
fn upgraded_bridge_retains_the_original_foundation_refund() {
    let mut building = Value::serialized(&LegacyBuilding {
        player: PlayerId(1),
        kind: BuildingKind::Bridge,
        state: ConstructionState::UnderConstruction,
        footprint: TileRect {
            min: TileCoord::new(4, 5),
            max: TileCoord::new(5, 10),
        },
        id: 45,
    })
    .unwrap();
    add_construction_paid(&mut building, &[(PlayerId(1), CivilisationRules::new(1))]).unwrap();
    let paid: Stockpile = field(&mut building, "construction_paid")
        .unwrap()
        .deserialized()
        .unwrap();
    assert_eq!(paid.wood, BuildingKind::Bridge.rules().cost.wood * 3);
    assert_eq!(*field(&mut building, "id").unwrap(), Value::from(45u32));
}

#[test]
fn preservation_checks_fields_and_sequence_order() {
    let expected = Value::Map(vec![
        ("ids".into(), Value::Array(vec![1u32.into(), 2u32.into()])),
        ("tick".into(), 9u32.into()),
    ]);
    let mut actual = expected.clone();
    actual.as_map_mut().unwrap().reverse();
    check_preserved(&expected, &actual, "save").unwrap();
    field(&mut actual, "ids")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(
        check_preserved(&expected, &actual, "save")
            .unwrap_err()
            .to_string(),
        "upgrade changed saved value at save.ids[0]"
    );
}

#[test]
fn named_exports_keep_bits_above_the_range_of_u64() {
    let bits = (1u128 << 109) | (1 << 14) | 3;
    let expected = Value::serialized(&bits).unwrap();
    let mut encoded = Vec::new();
    ciborium::into_writer(&expected, &mut encoded).unwrap();
    let exported: Value = ciborium::from_reader(encoded.as_slice()).unwrap();
    assert_eq!(exported.deserialized::<u128>().unwrap(), bits);
    check_preserved(&expected, &exported, "mask").unwrap();
}

#[test]
fn newly_supported_fields_copy_the_compiled_defaults() {
    let mut before = Value::Map(vec![("existing".into(), 1u32.into())]);
    let defaults = Value::Map(vec![
        ("existing".into(), 2u32.into()),
        ("supported".into(), Value::Array(Vec::new())),
        ("unknown".into(), 3u32.into()),
    ]);
    super::defaults::copy_defaults(&mut before, &defaults, &["supported", "not present"]).unwrap();
    assert_eq!(
        before,
        Value::Map(vec![
            ("existing".into(), 1u32.into()),
            ("supported".into(), Value::Array(Vec::new())),
        ])
    );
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
fn upgraded_civilisation_retains_its_combat_catalogue() {
    let mut rules = CivilisationRules::new(1);
    rules.set_unit_damage(
        UnitKind::Scout,
        NativeDamage {
            attacks: vec![(3, 10)],
            ..NativeDamage::default()
        },
    );
    let mut legacy = Value::serialized(&rules).unwrap();
    legacy
        .as_map_mut()
        .unwrap()
        .retain(|(key, _)| key.as_text() != Some("prices"));
    let catalogue = field(&mut legacy, "unit_damage")
        .unwrap()
        .as_map_mut()
        .unwrap();
    for (_, damage) in catalogue {
        damage
            .as_map_mut()
            .unwrap()
            .retain(|(key, _)| !matches!(key.as_text(), Some("blast" | "accuracy")));
    }

    defaults::civilisation(&mut legacy, &defaults::damage().unwrap()).unwrap();

    assert_eq!(legacy.deserialized::<CivilisationRules>().unwrap(), rules);
}

#[test]
fn upgraded_save_uses_the_native_types_and_keeps_its_statistics_archive() {
    let staging = tempfile::tempdir().unwrap();
    let source = staging.path().join("old.save");
    let upgrade = staging.path().join("new");
    let intermediate = staging.path().join("old.cbor");
    let legacy_bytes = b"sentinel from the pinned save writer";
    fs::write(&source, legacy_bytes).unwrap();
    let archive = source.with_extension("statistics");
    fs::create_dir(&archive).unwrap();
    fs::write(archive.join("history"), b"last game's history").unwrap();
    let mut snapshot = GameWorld::new(WorldConfig::new(64, 64, Seed(3)).unwrap())
        .unwrap()
        .snapshot([0; 32])
        .unwrap();
    snapshot.tick = 123;
    snapshot.version = 53;
    let mut world = Value::serialized(&snapshot).unwrap();
    world.as_map_mut().unwrap().retain(|(key, _)| {
        !key.as_text()
            .is_some_and(|name| defaults::EMPTY_WORLD_FIELDS.contains(&name))
    });
    strip_relic_victory_defaults(&mut world);
    let legacy = Value::Map(vec![
        ("version".into(), 47u16.into()),
        ("seats".into(), Value::Array(Vec::new())),
        ("world".into(), world),
        ("history".into(), Value::Null),
    ]);
    let card = SaveCard {
        id: "old".to_owned(),
        name: "Original".to_owned(),
        saved_at: 52,
        tick: 123,
        game_seconds: 6,
        map_hash: "ab".repeat(32),
        opponents: 0,
        units: 0,
        buildings: 0,
        bytes: legacy_bytes.len() as u64,
        save_ms: 52,
    };
    let json = serde_json::to_vec(&card).unwrap();
    fs::write(source.with_extension("json"), &json).unwrap();
    let portable = Value::Map(vec![
        ("schema".into(), 1u16.into()),
        ("save".into(), legacy),
        ("card".into(), Value::serialized(&card).unwrap()),
        (
            "source_checksum".into(),
            Value::serialized(blake3::hash(legacy_bytes).as_bytes()).unwrap(),
        ),
    ]);
    ciborium::into_writer(&portable, fs::File::create(&intermediate).unwrap()).unwrap();

    fs::write(&source, vec![0; legacy_bytes.len()]).unwrap();
    assert!(super::import_legacy_save(&intermediate, &source, &upgrade).is_err());
    assert!(!upgrade.exists());
    fs::write(&source, legacy_bytes).unwrap();

    let upgraded = super::import_legacy_save(&intermediate, &source, &upgrade).unwrap();
    let bytes = fs::read(&upgraded).unwrap();
    let (loaded, trailing) = postcard::take_from_bytes::<SaveFile>(&bytes).unwrap();
    assert!(trailing.is_empty());
    assert_eq!(loaded.version, aoe_server::SAVE_VERSION);
    assert_eq!(loaded.world.version, aoe_simulation::WORLD_SNAPSHOT_VERSION);
    assert_eq!(loaded.world.tick, 123);
    let card: SaveCard =
        serde_json::from_slice(&fs::read(upgraded.with_extension("json")).unwrap()).unwrap();
    assert_eq!(card.tick, loaded.world.tick);
    assert_eq!(card.bytes, bytes.len() as u64);
    assert_eq!(
        fs::read(upgrade.join("old.statistics/history")).unwrap(),
        b"last game's history"
    );
    assert!(super::import_legacy_save(&intermediate, &source, &upgrade).is_err());
    assert_eq!(fs::read(&source).unwrap(), legacy_bytes);
    assert_eq!(fs::read(source.with_extension("json")).unwrap(), json);
}

#[test]
fn upgraded_relic_victory_keeps_its_original_leader() {
    let leader = PlayerId(3);
    for (victory, expected) in [
        (
            Some(RelicVictory::Holding {
                player: leader,
                deadline: Tick(456),
            }),
            vec![leader],
        ),
        (Some(RelicVictory::Won(leader)), vec![leader]),
        (None, vec![]),
    ] {
        let saved_victory = Value::serialized(&victory).unwrap();
        let mut relics = Value::Map(vec![("victory".into(), saved_victory.clone())]);

        defaults::relics(&mut relics).unwrap();

        assert_eq!(*field(&mut relics, "victory").unwrap(), saved_victory);
        assert_eq!(
            *field(&mut relics, "allied_victory").unwrap(),
            Value::Array(Vec::new())
        );
        assert_eq!(
            field(&mut relics, "victors")
                .unwrap()
                .deserialized::<Vec<PlayerId>>()
                .unwrap(),
            expected
        );
    }
}

fn strip_relic_victory_defaults(world: &mut Value) {
    field(world, "relics")
        .unwrap()
        .as_map_mut()
        .unwrap()
        .retain(|(key, _)| !matches!(key.as_text(), Some("allied_victory" | "victors")));
}

#[test]
fn a_save_52_export_gains_the_navy_chat_and_relic_fields() {
    let staging = tempfile::tempdir().unwrap();
    let source = staging.path().join("old.save");
    let upgrade = staging.path().join("new");
    let intermediate = staging.path().join("old.cbor");
    let legacy_bytes = b"sentinel from the pinned save writer";
    fs::write(&source, legacy_bytes).unwrap();
    let archive = source.with_extension("statistics");
    fs::create_dir(&archive).unwrap();
    fs::write(archive.join("history"), b"last game's history").unwrap();
    let mut snapshot = GameWorld::new(WorldConfig::new(64, 64, Seed(3)).unwrap())
        .unwrap()
        .snapshot([0; 32])
        .unwrap();
    snapshot.tick = 123;
    snapshot.version = 58;
    let mut world = Value::serialized(&snapshot).unwrap();
    world
        .as_map_mut()
        .unwrap()
        .retain(|(key, _)| !matches!(key.as_text(), Some("navy" | "chat")));
    strip_relic_victory_defaults(&mut world);
    let legacy = Value::Map(vec![
        ("version".into(), 52u16.into()),
        ("seats".into(), Value::Array(Vec::new())),
        ("world".into(), world),
        ("history".into(), Value::Null),
    ]);
    let card = SaveCard {
        id: "old".to_owned(),
        name: "Original".to_owned(),
        saved_at: 52,
        tick: 123,
        game_seconds: 6,
        map_hash: "ab".repeat(32),
        opponents: 0,
        units: 0,
        buildings: 0,
        bytes: legacy_bytes.len() as u64,
        save_ms: 52,
    };
    let json = serde_json::to_vec(&card).unwrap();
    fs::write(source.with_extension("json"), &json).unwrap();
    let portable = Value::Map(vec![
        ("schema".into(), 1u16.into()),
        ("save".into(), legacy),
        ("card".into(), Value::serialized(&card).unwrap()),
        (
            "source_checksum".into(),
            Value::serialized(blake3::hash(legacy_bytes).as_bytes()).unwrap(),
        ),
    ]);
    ciborium::into_writer(&portable, fs::File::create(&intermediate).unwrap()).unwrap();

    fs::write(&source, vec![0; legacy_bytes.len()]).unwrap();
    assert!(super::import_legacy_save(&intermediate, &source, &upgrade).is_err());
    assert!(!upgrade.exists());
    fs::write(&source, legacy_bytes).unwrap();

    let upgraded = super::import_legacy_save(&intermediate, &source, &upgrade).unwrap();
    let bytes = fs::read(&upgraded).unwrap();
    let (loaded, trailing) = postcard::take_from_bytes::<SaveFile>(&bytes).unwrap();
    assert!(trailing.is_empty());
    assert_eq!(loaded.version, aoe_server::SAVE_VERSION);
    assert_eq!(loaded.world.version, aoe_simulation::WORLD_SNAPSHOT_VERSION);
    assert_eq!(loaded.world.tick, 123);
    let card: SaveCard =
        serde_json::from_slice(&fs::read(upgraded.with_extension("json")).unwrap()).unwrap();
    assert_eq!(card.tick, loaded.world.tick);
    assert_eq!(card.bytes, bytes.len() as u64);
    assert_eq!(
        fs::read(upgrade.join("old.statistics/history")).unwrap(),
        b"last game's history"
    );
    assert!(super::import_legacy_save(&intermediate, &source, &upgrade).is_err());
    assert_eq!(fs::read(&source).unwrap(), legacy_bytes);
    assert_eq!(fs::read(source.with_extension("json")).unwrap(), json);
}

#[test]
fn snapshot_77_import_requires_the_spy_gap_before_imported_units() {
    let mut game = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    game.spawn_unit(PlayerId(1), aoe_core::WorldPosition::new(1024, 1024))
        .unwrap();
    let mut world = game.snapshot([0; 32]).unwrap();
    world.version = 77;
    let encode = |world: &aoe_simulation::WorldSnapshot| {
        postcard::to_allocvec(&(62u16, Vec::<u8>::new(), world, None::<u8>)).unwrap()
    };
    let scout = UnitKind::Scout as u16;
    assert!(super::read_converted(&encode(&world), &[scout]).is_ok());
    world.units[0].unit.kind = UnitKind::Spy;
    assert!(super::read_converted(&encode(&world), &[66]).is_err());
    world.units[0].unit.kind = UnitKind::from_imported_land(0).unwrap();
    let converted = super::read_converted(&encode(&world), &[66]).unwrap();
    world.version = 78;
    assert_eq!(postcard::to_allocvec(&converted).unwrap(), encode(&world));
    assert!(super::read_converted(&encode(&world), &[66]).is_err());
}

use super::{SaveCard, check_archive};
use aoe_core::{PlayerId, Seed, WorldConfig};
use aoe_simulation::{GameWorld, UnitKind};
use ciborium::value::Value;
use std::fs;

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
    world.version = aoe_simulation::WORLD_SNAPSHOT_VERSION;
    assert_eq!(postcard::to_allocvec(&converted).unwrap(), encode(&world));
    assert!(super::read_converted(&encode(&world), &[66]).is_err());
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
    }
}

#[test]
fn unsupported_envelopes_fail_before_export() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("world.save");
    let output = dir.path().join("out");
    fs::write(
        source.with_extension("json"),
        serde_json::to_vec(&card(1)).unwrap(),
    )
    .unwrap();
    fs::write(&source, [61]).unwrap();
    let error = super::upgrade(&source, &output).unwrap_err();
    assert!(error.to_string().contains("expected save 62 / snapshot 77"));
    assert!(!output.exists());
}

#[test]
fn converted_world_and_statistics_are_only_published_with_matching_counts() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("world.save");
    let output = dir.path().join("out");
    let archive = source.with_extension("statistics");
    fs::create_dir(&archive).unwrap();
    fs::write(archive.join("history"), b"last game's history").unwrap();
    let mut world = GameWorld::new(WorldConfig::new(64, 64, Seed(3)).unwrap())
        .unwrap()
        .snapshot([0; 32])
        .unwrap();
    world.tick = 123;
    world.version = 77;
    let bytes = postcard::to_allocvec(&(62u16, Vec::<u8>::new(), &world, None::<u8>)).unwrap();
    fs::write(&source, &bytes).unwrap();
    let listing = card(bytes.len() as u64);
    let json = serde_json::to_vec(&listing).unwrap();
    fs::write(source.with_extension("json"), &json).unwrap();
    super::validate_source(&source, &listing).unwrap();
    assert!(super::validate_source(&source, &card(0)).is_err());
    let converted = || super::read_converted(&bytes, &[]).unwrap();
    let mut incorrect = listing.clone();
    incorrect.units = 1;
    assert!(super::write_current(&source, &output, incorrect, converted()).is_err());
    assert!(!output.exists());
    let saved = super::write_current(&source, &output, listing, converted()).unwrap();
    let data = fs::read(&saved).unwrap();
    let (loaded, trailing) = postcard::take_from_bytes::<super::SaveFile>(&data).unwrap();
    assert!(trailing.is_empty());
    assert_eq!(loaded.version, aoe_server::SAVE_VERSION);
    world.version = aoe_simulation::WORLD_SNAPSHOT_VERSION;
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

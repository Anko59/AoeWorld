use super::{SaveCard, check_archive, is_source};
use aoe_core::{Camp, PlayerId, Seed, TileCoord, WorldConfig};
use aoe_simulation::{GameWorld, WORLD_SNAPSHOT_VERSION};
use ciborium::value::Value;
use std::fs;

/// `world` as a save from before the camps holds it.
fn encode_old(world: &aoe_simulation::WorldSnapshot) -> Vec<u8> {
    let mut bytes = encode(world);
    let at = super::camps_offset(&bytes).unwrap();
    assert_eq!(bytes.remove(at), super::NO_CAMPS);
    bytes
}

fn encode(world: &aoe_simulation::WorldSnapshot) -> Vec<u8> {
    postcard::to_allocvec(&(62u16, Vec::<u8>::new(), world, None::<u8>)).unwrap()
}

fn small_world(seed: u64) -> aoe_simulation::WorldSnapshot {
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

/// A village at work, and where its camps stand in the encoded save: the first
/// byte that changes when its player lays one out.
fn village() -> (aoe_simulation::WorldSnapshot, usize) {
    let mut game = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    let owner = PlayerId(1);
    game.initialize_village(owner, TileCoord::new(30, 30))
        .unwrap();
    let world = game.snapshot([0; 32]).unwrap();
    let camp = Camp {
        name: "Front".into(),
        sites: vec![],
    };
    game.set_camp(owner, 0, Some(camp)).unwrap();
    let with_camp = encode(&game.snapshot([0; 32]).unwrap());
    let at = encode(&world)
        .iter()
        .zip(&with_camp)
        .position(|(without, with)| without != with)
        .unwrap();
    (world, at)
}

#[test]
fn a_save_from_before_the_camps_reads_as_one_without_camps() {
    let (mut world, at) = village();
    let expected = encode(&world);
    world.version = 82;
    let mut current = encode(&world);
    assert_eq!(current.remove(at), super::NO_CAMPS);
    assert_eq!(super::camps_offset(&current).unwrap(), at);
    let converted = super::convert(&current).unwrap();
    assert_eq!(postcard::to_allocvec(&converted).unwrap(), expected);
    assert!(super::convert(&current[..current.len() - 1]).is_err());
    for other in [78, 81, WORLD_SNAPSHOT_VERSION] {
        world.version = other;
        assert!(super::convert(&encode(&world)).is_err());
    }
}

#[test]
fn the_saved_envelope_decides_whether_a_save_is_converted() {
    let mut world = small_world(5);
    for (version, expected) in [(81, false), (82, true), (WORLD_SNAPSHOT_VERSION, false)] {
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
        assert!(error.to_string().contains("expected save 62 / snapshot 82"));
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
    world.version = 82;
    let bytes = encode_old(&world);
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

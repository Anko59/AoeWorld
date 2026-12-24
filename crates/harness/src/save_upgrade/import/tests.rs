use super::super::shift;
use super::{SaveCard, check_archive, check_codes, source_snapshot};
use aoe_core::{PlayerId, Seed, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, UNIT_COMBAT, UnitCombat, UnitKind, WORLD_SNAPSHOT_VERSION};
use ciborium::value::Value;
use std::{collections::BTreeMap, fs};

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

#[test]
fn only_converted_snapshots_78_and_81_are_raised_to_the_current_version() {
    let mut game = GameWorld::new(WorldConfig::new(64, 64, Seed(7)).unwrap()).unwrap();
    game.spawn_unit(PlayerId(1), WorldPosition::new(1024, 1024))
        .unwrap();
    let mut world = game.snapshot([0; 32]).unwrap();
    for source in [78, 81] {
        world.version = source;
        let converted = super::read_converted(&encode(&world)).unwrap();
        world.version = WORLD_SNAPSHOT_VERSION;
        assert_eq!(postcard::to_allocvec(&converted).unwrap(), encode(&world));
    }
    assert!(super::read_converted(&encode(&world)).is_err());
    for other in [77, 79, 80] {
        world.version = other;
        assert!(super::read_converted(&encode(&world)).is_err());
    }
}

#[test]
fn the_saved_envelope_decides_whether_a_save_is_converted() {
    let mut world = small_world(5);
    for (version, expected) in [(77, None), (78, Some(78)), (80, None), (81, Some(81))] {
        world.version = version;
        assert_eq!(source_snapshot(&encode(&world)), expected);
    }
    world.version = WORLD_SNAPSHOT_VERSION;
    assert_eq!(source_snapshot(&encode(&world)), None);
    world.version = 81;
    let other_envelope = postcard::to_allocvec(&(61u16, Vec::<u8>::new(), &world, None::<u8>));
    assert_eq!(source_snapshot(&other_envelope.unwrap()), None);
    assert_eq!(source_snapshot(&[61]), None);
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
    let mut world = small_world(9);
    world.version = 80;
    for bytes in [vec![61], encode(&world)] {
        fs::write(&source, &bytes).unwrap();
        fs::write(
            source.with_extension("json"),
            serde_json::to_vec(&card(bytes.len() as u64)).unwrap(),
        )
        .unwrap();
        let error = super::upgrade(&source, &output, None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("expected save 62 / snapshot 78 or 81")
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
    world.version = 78;
    let bytes = encode(&world);
    fs::write(&source, &bytes).unwrap();
    let listing = card(bytes.len() as u64);
    let json = serde_json::to_vec(&listing).unwrap();
    fs::write(source.with_extension("json"), &json).unwrap();
    super::validate_source(&source, &listing).unwrap();
    assert!(super::validate_source(&source, &card(0)).is_err());
    let converted = || super::read_converted(&bytes).unwrap();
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
fn every_old_unit_code_lands_on_the_same_unit_and_never_on_a_council_seat() {
    let land = usize::from(shift::OLD_COUNT) - usize::from(shift::FIRST_MOVED) - 24;
    assert_eq!(land, 320);
    assert_eq!(
        usize::from(shift::OLD_COUNT + shift::INSERTED),
        UnitKind::COUNT
    );
    assert_eq!(
        usize::from(shift::FIRST_MOVED + shift::INSERTED),
        UnitKind::ALL.len()
    );
    for code in 0..shift::FIRST_MOVED {
        assert_eq!(shift::unit_code(code), code);
    }
    for slot in 0..land {
        let old = shift::FIRST_MOVED + slot as u16;
        let moved = UnitKind::from_code(shift::unit_code(old));
        assert_eq!(moved, UnitKind::from_imported_land(slot));
    }
    for slot in 0..24 {
        let old = shift::FIRST_MOVED + (land + slot) as u16;
        let moved = UnitKind::from_code(shift::unit_code(old));
        assert_eq!(moved, UnitKind::from_imported_naval(slot));
    }
    for old in shift::FIRST_MOVED..shift::OLD_COUNT {
        let moved = UnitKind::from_code(shift::unit_code(old)).unwrap();
        assert!(!moved.is_councillor() && moved.is_imported());
    }
    // The old numbering read under the current types is exactly what the
    // exporter holds in memory before it writes: the first imported land unit
    // is then a council seat, until the shift moves it.
    assert!(
        UnitKind::from_code(shift::FIRST_MOVED)
            .unwrap()
            .is_councillor()
    );
}

#[derive(serde::Serialize)]
struct OldTables {
    #[serde(serialize_with = "shift::slots")]
    rows: Vec<Option<UnitCombat>>,
    #[serde(serialize_with = "shift::kills")]
    kills: BTreeMap<u16, u32>,
}

#[derive(serde::Deserialize)]
struct NewTables {
    rows: Vec<Option<UnitCombat>>,
    kills: BTreeMap<u16, u32>,
}

#[test]
fn per_kind_rows_and_victim_tallies_move_with_their_kinds() {
    let built_in = usize::from(shift::FIRST_MOVED);
    let mut rows: Vec<_> = UNIT_COMBAT[..built_in].iter().copied().map(Some).collect();
    rows[0] = None;
    let first_land = shift::FIRST_MOVED;
    let first_naval = shift::FIRST_MOVED + 320;
    let old = OldTables {
        rows: rows.clone(),
        kills: BTreeMap::from([(10, 3), (first_land, 5), (first_naval, 2)]),
    };
    let bytes = postcard::to_allocvec(&old).unwrap();
    let new: NewTables = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(new.rows.len(), UnitKind::ALL.len());
    assert_eq!(&new.rows[..built_in], &rows[..]);
    assert!(new.rows[built_in..].iter().all(Option::is_none));
    let kind = |code: u16| UnitKind::from_code(code);
    assert_eq!(new.kills.len(), 3);
    assert_eq!(new.kills[&10], 3);
    assert_eq!(kind(73), UnitKind::from_imported_land(0));
    assert_eq!(new.kills[&73], 5);
    assert_eq!(kind(393), UnitKind::from_imported_naval(0));
    assert_eq!(new.kills[&393], 2);

    let short = OldTables {
        rows: rows[1..].to_vec(),
        kills: BTreeMap::new(),
    };
    assert!(postcard::to_allocvec(&short).is_err());
    let unknown = OldTables {
        rows,
        kills: BTreeMap::from([(shift::OLD_COUNT, 1)]),
    };
    assert!(postcard::to_allocvec(&unknown).is_err());
}

#[test]
fn the_converted_world_is_checked_against_the_original_codes() {
    let mut game = GameWorld::new(WorldConfig::new(64, 64, Seed(4)).unwrap()).unwrap();
    for x in 0..3 {
        game.spawn_unit(PlayerId(1), WorldPosition::new(1024 + 512 * x, 1024))
            .unwrap();
    }
    let mut old = game.snapshot([0; 32]).unwrap();
    assert!(old.units.len() >= 3);
    // The original under the current types: its imported land and naval units
    // still hold their old codes, 67 and 387.
    let old_kinds = [
        UnitKind::Villager,
        UnitKind::from_code(shift::FIRST_MOVED).unwrap(),
        UnitKind::from_code(shift::FIRST_MOVED + 320).unwrap(),
    ];
    let new_kinds = [
        UnitKind::Villager,
        UnitKind::from_imported_land(0).unwrap(),
        UnitKind::from_imported_naval(0).unwrap(),
    ];
    for (record, kind) in old.units.iter_mut().zip(old_kinds) {
        record.unit.kind = kind;
    }
    let mut new = old.clone();
    for (record, kind) in new.units.iter_mut().zip(new_kinds) {
        record.unit.kind = kind;
    }
    check_codes(&old, &new).unwrap();

    // A conversion that left an imported unit at its old code made it a council seat.
    for broken in [1, 2] {
        let mut wrong = new.clone();
        wrong.units[broken].unit.kind = old_kinds[broken];
        assert!(check_codes(&old, &wrong).is_err());
    }
    let mut fewer = new.clone();
    fewer.units.pop();
    assert!(check_codes(&old, &fewer).is_err());
}

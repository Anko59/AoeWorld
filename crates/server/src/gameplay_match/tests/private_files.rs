//! Files written for others name civilisations by id and catalogue hash. Nothing of the
//! catalogue is in them, and they load only with that catalogue. All data here is made up.
use super::*;
use crate::civilisations::{
    Civilisation, CivilisationPack, CivilisationTreeNode, Civilisations, TreeKind,
};
use crate::gameplay_match::saves::SaveFile;
use crate::{HeadlessMatch, HeadlessPlan, map_store, replay::RecordTo};
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use aoe_simulation::{CivilisationRefs, StageList};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
};

/// Words that exist only in the made-up catalogue.
const SECRETS: [&str; 2] = ["Xqsecretdescription", "Zzqsecretupgrade"];
const NAMES: [&str; 2] = ["Qzvarnians", "Wkorrelians"];

fn catalogue(directory: &Path, names: [&str; 2]) -> (std::path::PathBuf, Civilisations) {
    let civilisation = |id: u16, name: &str| Civilisation {
        id,
        name: name.into(),
        era: "base".into(),
        emblem: format!("{}.png", "c".repeat(64)),
        description: SECRETS[0].into(),
        starting_scout_id: None,
        tree: vec![CivilisationTreeNode {
            id: 22,
            name: SECRETS[1].into(),
            kind: TreeKind::Tech,
            available: true,
            age: Some(1),
            building: Some(109),
            link: None,
            link_kind: None,
            trigger_tech: None,
            node_type: Some("Research".into()),
        }],
        objects: BTreeMap::new(),
        research: BTreeMap::new(),
        passive: Vec::new(),
        team: Vec::new(),
        age_passive: Default::default(),
    };
    let pack = CivilisationPack {
        dat_blake3: "d".repeat(64),
        civilisations: vec![civilisation(7, names[0]), civilisation(9, names[1])],
    };
    let path = directory.join(format!("{}.json", names[0]));
    std::fs::write(&path, serde_json::to_vec(&pack).unwrap()).unwrap();
    let loaded = Civilisations::load(&path).unwrap();
    (path, loaded)
}

fn package(directory: &Path) -> String {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    map_store::persist(Some(directory), &package).expect("package stored");
    package.content_hash_hex()
}

fn files(directory: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        if entry.path().is_dir() {
            found.extend(files(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}

/// The bytes, and after them every gzip stream in them unpacked: notes of the map and event logs
/// are packed, and a word inside them does not show in the bytes of the file.
fn unpacked(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut found = vec![bytes.to_vec()];
    for (at, _) in bytes
        .windows(3)
        .enumerate()
        .filter(|(_, start)| *start == [0x1f, 0x8b, 8])
    {
        let mut plain = Vec::new();
        // A cut stream still gives what it holds.
        let _ = flate2::read::GzDecoder::new(&bytes[at..]).read_to_end(&mut plain);
        found.push(plain);
    }
    found
}

fn holds(streams: &[Vec<u8>], word: &str) -> bool {
    streams.iter().any(|bytes| {
        bytes
            .windows(word.len())
            .any(|window| window == word.as_bytes())
    })
}

/// The search finds a word packed in the middle of a larger file.
#[test]
fn the_search_reads_packed_streams() {
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(SECRETS[0].repeat(20).as_bytes()).unwrap();
    let mut file = b"before".to_vec();
    file.extend(packed.finish().unwrap());
    file.extend(b"after");
    assert!(!holds(std::slice::from_ref(&file), &SECRETS[0].repeat(2)));
    assert!(holds(&unpacked(&file), &SECRETS[0].repeat(2)));
}

#[tokio::test]
async fn files_of_a_game_name_civilisations_and_hold_nothing_of_the_catalogue() {
    let store = tempfile::tempdir().unwrap();
    let private = tempfile::tempdir().unwrap();
    let written = tempfile::tempdir().unwrap();
    let (_, civilisations) = catalogue(private.path(), NAMES);
    let plan = HeadlessPlan {
        package_directory: store.path().to_owned(),
        map_hash: package(store.path()),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: Some(civilisations.clone()),
    };
    let folder = written.path().join("recording");
    let to = RecordTo {
        folder: folder.clone(),
        revision: "test".into(),
        marks: Default::default(),
    };
    let game = HeadlessMatch::start_recorded(&plan, None, None, &to)
        .await
        .unwrap();
    game.save_every(300, &written.path().join("saves"))
        .await
        .unwrap();
    game.note_every(10, &written.path().join("notes"))
        .await
        .unwrap();
    let events = written.path().join("events.tsv.gz");
    game.log_events(&events).await.unwrap();
    for _ in 0..700 {
        game.tick().await.unwrap();
    }
    game.finish_events().await.unwrap();
    game.gameplay()
        .save_moment(&written.path().join("moment"), Default::default())
        .await
        .unwrap();
    let list = game
        .gameplay()
        .inspect_scale_world(|world| world.stage_list())
        .await;
    let stage = written.path().join("stage.json");
    std::fs::write(&stage, serde_json::to_vec(&list).unwrap()).unwrap();
    std::fs::write(
        written.path().join("end.snapshot"),
        game.snapshot_bytes().await.unwrap(),
    )
    .unwrap();
    game.gameplay().finish_recording().await.unwrap();

    // Every seat is named, by id and the hash of the file.
    let refs = list.civilisations.clone().expect("named civilisations");
    assert_eq!(refs.catalogue, civilisations.hex());
    assert_eq!(refs.seats.len(), 2);
    assert!(refs.seats.iter().all(|(_, id)| [7, 9].contains(id)));
    let written_files = files(written.path());
    let saves: Vec<_> = written_files
        .iter()
        .filter(|path| path.extension().is_some_and(|end| end == "save"))
        .collect();
    assert!(saves.len() >= 3, "start, periodic and moment: {saves:?}");
    for save in &saves {
        let card: serde_json::Value =
            serde_json::from_slice(&std::fs::read(save.with_extension("json")).unwrap()).unwrap();
        let card: CivilisationRefs = serde_json::from_value(card["civilisations"].clone()).unwrap();
        assert_eq!(card, refs);
    }
    // No save holds any rules, so none of the catalogue's numbers or effects.
    for save in &saves {
        let mut file: SaveFile = postcard::from_bytes(&std::fs::read(save).unwrap()).unwrap();
        assert!(
            file.world.take_civilisations().is_empty(),
            "rules in {}",
            save.display()
        );
    }
    let bytes = std::fs::read(written.path().join("end.snapshot")).unwrap();
    let (_, mut world): (Option<CivilisationRefs>, aoe_simulation::WorldSnapshot) =
        postcard::from_bytes(&bytes).unwrap();
    assert!(world.take_civilisations().is_empty());

    let (mut noted, mut logged) = (false, false);
    for path in &written_files {
        let streams = unpacked(&std::fs::read(path).unwrap());
        let notes = path.ends_with("map.notes");
        let log = *path == events;
        let held: usize = streams[1..].iter().map(Vec::len).sum();
        noted |= notes && held > 1_000;
        logged |= log && holds(&streams, "events\t");
        // Names of civilisations may be told in notes and event logs; nothing else may.
        let allowed: &[&str] = if notes || log { &NAMES } else { &[] };
        for word in SECRETS.iter().chain(&NAMES) {
            assert!(
                allowed.contains(word) || !holds(&streams, word),
                "{word} is in {}",
                path.display()
            );
        }
    }
    assert!(noted && logged, "notes and events have content");

    // The recording loads with its catalogue, to the recorded world.
    let save = written_files
        .iter()
        .find(|path| path.to_string_lossy().ends_with("-start.save"))
        .unwrap();
    let hz = crate::Config::DEFAULT_SIM_HZ;
    let (service, _) =
        GameplayService::from_saved_cut(save, store.path(), (hz, None), None, Some(&civilisations))
            .unwrap();
    service
        .inspect_scale_world(|world| {
            assert_eq!(world.civilisation_refs(), Some(refs.clone()));
            assert_eq!(world.seat_civilisations().count(), 2);
        })
        .await;

    // Without it, or with another, nothing loads.
    let error = GameplayService::from_saved_replay(save, store.path(), hz)
        .err()
        .expect("no catalogue");
    assert!(error.contains(&civilisations.hex()), "{error}");
    let (_, other) = catalogue(private.path(), ["Another", "Second"]);
    let error = GameplayService::from_saved_cut(save, store.path(), (hz, None), None, Some(&other))
        .err()
        .expect("another catalogue");
    assert!(error.contains("the one here is"), "{error}");
    let stored: StageList = serde_json::from_slice(&std::fs::read(&stage).unwrap()).unwrap();
    let bare = HeadlessPlan {
        civilisations: None,
        ..plan.clone()
    };
    assert!(HeadlessMatch::from_stage(&bare, &stored).await.is_err());
    let snapshot = std::fs::read(written.path().join("end.snapshot")).unwrap();
    assert!(
        HeadlessMatch::from_snapshot(&bare, &snapshot, None, None)
            .await
            .is_err()
    );
    let (again, _) = HeadlessMatch::from_stage(&plan, &stored).await.unwrap();
    let again = again
        .gameplay()
        .inspect_scale_world(|world| world.stage_list())
        .await;
    assert_eq!(again.civilisations, stored.civilisations);

    // A later leg lays the list with its own seed: who has which civilisation comes from the list.
    let reseeded = HeadlessPlan {
        seed: 99,
        ..plan.clone()
    };
    let (later, _) = HeadlessMatch::from_stage(&reseeded, &stored).await.unwrap();
    let later = later
        .gameplay()
        .inspect_scale_world(|world| world.stage_list())
        .await;
    assert_eq!(later.civilisations, stored.civilisations);
    // A snapshot and its catalogue give the same seats again, as a league game that goes on does.
    let gone_on = HeadlessMatch::from_snapshot(&plan, &snapshot, None, None)
        .await
        .unwrap();
    let gone_on = gone_on
        .gameplay()
        .inspect_scale_world(|world| world.civilisation_refs())
        .await;
    assert_eq!(gone_on, Some(refs.clone()));

    // A part of the map where a seat has buildings and no unit keeps its civilisation.
    let mut emptied = stored.clone();
    let seat = refs.seats[1].0;
    emptied.units.retain(|unit| unit.player != seat);
    assert!(emptied.buildings.iter().any(|b| b.player == seat));
    let whole = aoe_core::TileRect::from_xywh(0, 0, 100_000, 100_000);
    let cut = crate::saved_start::cut_list(&emptied, whole);
    assert_eq!(cut.civilisations, stored.civilisations);

    // Nothing that reads a save goes on without the catalogue either.
    assert!(crate::saved_start::ReadSave::open(save).is_err());
}

#[test]
fn a_servers_own_match_keeps_the_rules_in_its_saves() {
    let private = tempfile::tempdir().unwrap();
    let (_, civilisations) = catalogue(private.path(), NAMES);
    let store = tempfile::tempdir().unwrap();
    let hash = package(store.path());
    let package = crate::read_package(&store.path().join(format!("{hash}.json"))).unwrap();
    let rules = MatchRules {
        civilisations: civilisations.catalog().seats(Some(&[Some(7), Some(9)]), 2),
        ..MatchRules::default()
    };
    let (service, _) = GameplayService::from_match_rules(
        package,
        None,
        &[false, false],
        &rules,
        &AtomicUsize::new(0),
        &|| false,
    )
    .unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let card = runtime
        .block_on(service.save_game(folder.path().to_owned(), "mine".into()))
        .unwrap();
    assert_eq!(card.civilisations, None);
    // It loads without any catalogue, civilisations and all.
    let save = folder.path().join(format!("{}.save", card.id));
    let (resumed, _) =
        GameplayService::from_saved_replay(&save, store.path(), crate::Config::DEFAULT_SIM_HZ)
            .unwrap();
    let held =
        runtime.block_on(resumed.inspect_scale_world(|world| world.seat_civilisations().count()));
    assert_eq!(held, 2);
}

/// On the real, private catalogue: the hash files name it by is the pinned one. Skipped, saying
/// so, where the file is not there. `AOE_REAL_CATALOGUE` names it, else the installed one.
#[test]
fn the_real_catalogue_is_named_by_the_pinned_hash() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = std::env::var_os("AOE_REAL_CATALOGUE").map_or_else(
        || root.join("local-assets/civilisations.json"),
        std::path::PathBuf::from,
    );
    if !path.is_file() {
        eprintln!(
            "skipped: no real civilisation catalogue at {}",
            path.display()
        );
        return;
    }
    let pin = std::fs::read_to_string(root.join("gates/benchmark/civilisations.blake3")).unwrap();
    assert_eq!(Civilisations::load(&path).unwrap().hex(), pin.trim());
}

/// A league's later leg takes its catalogue before the file is removed, so that no AI built
/// beside it can read it, and resumes the save with what it holds.
#[tokio::test]
async fn a_league_save_resumes_after_the_catalogue_file_is_gone() {
    let (store, private) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (path, civilisations) = catalogue(private.path(), NAMES);
    let plan = HeadlessPlan {
        package_directory: store.path().to_owned(),
        map_hash: package(store.path()),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: true,
        civilisations: Some(civilisations),
    };
    let game = HeadlessMatch::start(&plan).await.unwrap();
    let folder = tempfile::tempdir().unwrap();
    let card = game
        .gameplay()
        .save_game(folder.path().to_owned(), "leg".into())
        .await
        .unwrap();
    let refs = card.civilisations.clone().expect("named civilisations");
    std::fs::remove_file(path).unwrap();
    let save = folder.path().join(format!("{}.save", card.id));
    let configs = [aoe_ai::Config::default()];
    let resumed = HeadlessMatch::resume_night(&plan, &configs, &save, vec![[0, 0]])
        .await
        .unwrap();
    let held = resumed
        .gameplay()
        .inspect_scale_world(|world| world.civilisation_refs())
        .await;
    assert_eq!(held, Some(refs));
}

/// The pictures of the contests are moments on a piece of land, named beside the save.
#[tokio::test(flavor = "multi_thread")]
async fn a_moment_on_a_piece_of_land_opens_on_the_piece_named_beside_it() {
    use aoe_core::{TileCoord, TileRect};
    let store = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: store.path().to_owned(),
        map_hash: package(store.path()),
        seats: 0,
        seed: 0,
        late_game_percent: None,
        record_orders: false,
        human: false,
        civilisations: None,
    };
    let piece = |x, w| TileRect::new(TileCoord::new(x, 8), TileCoord::new(x + w, 32));
    let cut = piece(8, 48);
    let mut world = HeadlessMatch::bare_region(store.path(), &plan.map_hash, Some(cut))
        .await
        .unwrap();
    let dry = (0..48 * 24).map(|i| TileCoord::new(i % 48, i / 48));
    let dry = dry.into_iter().find(|&tile| world.tile_passable(tile));
    let at = aoe_core::WorldPosition::from_tile_center(dry.unwrap()).unwrap();
    world.spawn_unit(aoe_core::PlayerId(0), at).unwrap();
    let mut hash = [0; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&plan.map_hash[2 * i..2 * i + 2], 16).unwrap();
    }
    let named = None::<CivilisationRefs>;
    let bytes = postcard::to_allocvec(&(named, world.snapshot(hash).unwrap())).unwrap();
    let game = HeadlessMatch::from_snapshot(&plan, &bytes, Some(cut), None)
        .await
        .unwrap();
    let folder = store.path().join("moment");
    let gameplay = game.gameplay();
    gameplay
        .save_moment(&folder, Default::default())
        .await
        .unwrap();

    let open = || GameplayService::open_moment(&folder, store.path(), 10);
    let name = |cut: &TileRect| {
        std::fs::write(folder.join("cut.json"), serde_json::to_vec(cut).unwrap()).unwrap();
    };
    name(&piece(1 << 20, 48));
    assert!(open().await.is_err(), "off the map");
    std::fs::write(folder.join("cut.json"), "{}").unwrap();
    assert!(open().await.is_err(), "no piece");
    name(&cut);
    let size = |world: &aoe_simulation::GameWorld| world.config().width_tiles;
    assert_eq!(open().await.unwrap().inspect_scale_world(size).await, 48);
}

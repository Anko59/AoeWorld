use aoe_assets::{de, pack};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[path = "de_import/environment.rs"]
mod environment;
#[path = "de_import/fixture.rs"]
mod fixture;
#[path = "de_import/garrison_flags.rs"]
mod garrison_flags;
#[path = "de_import/heroes.rs"]
mod heroes;
#[path = "de_import/spy_engineer.rs"]
mod spy_engineer;

#[path = "de_import/unit_timelines.rs"]
mod unit_timelines;

#[test]
fn real_siege_stone_has_thirty_native_rotation_cells() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let path = Path::new(&root).join("resources/_common/drs/graphics/p_mangonel_x1.sld");
    let frames = aoe_assets::sld::parse(&fs::read(path).unwrap()).unwrap();
    assert_eq!(frames.len(), 30);
    assert!(frames.iter().all(|f| f.main.is_some()));
    assert!(frames.windows(2).any(|w| w[0].main != w[1].main));
}

#[test]
fn real_galley_bolt_has_thirty_two_native_direction_cells() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let path = Path::new(&root).join("resources/_common/drs/graphics/p_bolt_x1.sld");
    let frames = aoe_assets::sld::parse(&fs::read(path).unwrap()).unwrap();
    assert_eq!(frames.len(), 32);
    assert!(frames.iter().all(|f| f.main.is_some()));
}

struct CurrentDirectory(PathBuf);

impl Drop for CurrentDirectory {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

/// One 8x8 frame with a single 4x4 BC1 main block at (4,4) and a player block.
fn sld() -> Vec<u8> {
    let mut file = b"SLDX".to_vec();
    file.extend_from_slice(&[4, 0, 1, 0, 0, 0, 16, 0, 0xFF, 0, 0, 0]);
    for value in [8u16, 8, 2, 3] {
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&[0b1_0001, 0, 0, 0]);
    let mut main = Vec::new();
    for value in [4u16, 4, 8, 8] {
        main.extend_from_slice(&value.to_le_bytes());
    }
    main.extend_from_slice(&[0, 0, 1, 0, 0, 1]);
    main.extend_from_slice(&[0x00, 0xF8, 0x1F, 0x00, 0, 0, 0, 0]);
    file.extend_from_slice(&((main.len() + 4) as u32).to_le_bytes());
    file.extend(main);
    while !(file.len() - 16).is_multiple_of(4) {
        file.push(0);
    }
    let mut mask = vec![0, 0, 1, 0, 0, 1];
    mask.extend_from_slice(&[119, 0, 0, 0, 0, 0, 0, 0]);
    file.extend_from_slice(&((mask.len() + 4) as u32).to_le_bytes());
    file.extend(mask);
    while !(file.len() - 16).is_multiple_of(4) {
        file.push(0);
    }
    file
}

fn dds() -> Vec<u8> {
    let mut bytes = vec![0u8; 128];
    bytes[..4].copy_from_slice(b"DDS ");
    bytes[4..8].copy_from_slice(&124u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&32u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&32u32.to_le_bytes());
    bytes[84..88].copy_from_slice(b"DXT1");
    for _ in 0..64 {
        bytes.extend_from_slice(&[0x00, 0xF8, 0x1F, 0x00, 0, 0, 0, 0]);
    }
    bytes
}

#[test]
fn synthetic_install_imports_into_a_verified_pack_with_previews_and_table() {
    let temporary = tempfile::tempdir().expect("tempdir");
    let original = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(temporary.path()).expect("enter tempdir");
    let _restore = CurrentDirectory(original);
    let graphics = Path::new("install/resources/_common/drs/graphics");
    let textures = Path::new("install/resources/_common/terrain/textures/2x");
    fs::create_dir_all(graphics).unwrap();
    fs::create_dir_all(textures).unwrap();
    fixture::actors(Path::new("install"));
    fs::write(graphics.join("b_dark_house_age1_x1.sld"), sld()).unwrap();
    fs::write(textures.join("g_fm1.dds"), dds()).unwrap();

    let report = de::import(Path::new("install"), Path::new("local-assets/packs")).expect("import");
    let manifest = pack::verify(&report.pack).expect("verify");
    let actors = pack::verify(&report.pack.join("actors")).expect("verify actors");
    let interface: aoe_assets::catalog::interface::Interface =
        serde_json::from_slice(&fs::read(report.pack.join("interface.json")).unwrap()).unwrap();
    fixture::theme::check(&interface);
    assert_eq!(interface.cursors.len(), 48);
    for side in [32, 48] {
        let cursor = &interface.cursors[&format!("attack-{side}")];
        assert_eq!((cursor.art.width, cursor.art.height), (side, side));
        assert_eq!(cursor.hot, [2, 3]);
    }
    for id in fixture::HERO_PORTRAITS {
        assert!(interface.units.contains_key(&i32::from(id)), "hero {id}");
        assert!(
            manifest
                .frames
                .iter()
                .any(|f| f.source == format!("de/interface/{id}.dds"))
        );
    }
    let native: Vec<_> = manifest
        .frames
        .iter()
        .chain(&actors.frames)
        .filter(|f| f.native.is_some())
        .collect();
    assert_eq!(
        native.len(),
        187_650,
        "every native unit/stone source cell is chunked"
    );
    assert_eq!(
        manifest.chunks.len(),
        1,
        "synthetic identical cells deduplicate"
    );
    assert_eq!(
        manifest.pages.len(),
        1,
        "native timelines consume no PNG area"
    );
    let imperial = actors.buildings.iter().find(|b| b.unit_id == 142).unwrap();
    let fire = &imperial.damage[0].parts[0];
    assert_eq!(fire.source, "de/particles/fire_fixture");
    assert_eq!(fire.frame_rate, 0.5);
    assert_eq!(
        actors
            .frames
            .iter()
            .filter(|f| f.source == fire.source && f.native.is_some())
            .count(),
        2
    );
    let house = manifest
        .frames
        .iter()
        .find(|f| f.source == "de/b_dark_house_age1_x1.sld")
        .expect("house frame");
    // Cropped to the 4x4 layer at (4,4); the anchor (2,3) moves by the crop.
    assert_eq!((house.width, house.height), (4, 4));
    assert_eq!((house.anchor_x, house.anchor_y), (-2, -1));
    let location = house.native.expect("buildings are streamed");
    let chunk = fs::read(
        report
            .pack
            .join(&manifest.chunks[usize::from(location.chunk)].file),
    )
    .unwrap();
    let planes = pack::compressed::decode_frame(
        location.slice(&chunk).unwrap(),
        [house.width, house.height],
    )
    .unwrap();
    assert_eq!(
        &planes[1][..4],
        &[1, 0, 0, 119],
        "low player mask survives lossless native serialization"
    );
    assert_eq!(
        manifest.buildings.len(),
        aoe_assets::catalog::MAX_COMPOSITIONS
    );
    let farm = manifest
        .frames
        .iter()
        .find(|f| f.source == "de/terrain/g_fm1.dds")
        .expect("farm");
    assert_eq!((farm.width, farm.height), (32, 32));
    assert_eq!(
        report.entries.len(),
        304,
        "native sources include specialist poses, construction, ammunition and particle effects"
    );
    assert_eq!(
        manifest
            .frames
            .iter()
            .filter(|f| f.source == "de/p_mangonel_x1.sld")
            .count(),
        30
    );
    assert_eq!(
        actors
            .frames
            .iter()
            .filter(|f| f.source
                == aoe_assets::catalog::units::SPRITES
                    [aoe_assets::catalog::units::Pose::MilitiaAttack as usize]
                    .manifest_source())
            .count(),
        481
    );
    use aoe_assets::catalog::units::{Pose, SPRITES};
    for pose in [
        Pose::GeneralStand,
        Pose::GeneralWalk,
        Pose::GeneralAttack,
        Pose::GeneralDie,
        Pose::GeneralDecay,
        Pose::RelicStand,
        Pose::MonkWithRelicStand,
        Pose::MonkWithRelicWalk,
    ] {
        let source = SPRITES[pose as usize];
        assert_eq!(
            actors
                .frames
                .iter()
                .filter(|f| f.source == source.manifest_source())
                .count(),
            source.frames() as usize
        );
    }
    assert!(
        !report.absent.is_empty(),
        "other selections are reported absent"
    );

    let table = fs::read_to_string("local-assets/de-table.md").unwrap();
    assert!(table.contains("de/b_dark_house_age1_x1.sld"));
    // A second import is idempotent.
    assert_eq!(
        de::import(Path::new("install"), Path::new("local-assets/packs"))
            .unwrap()
            .pack,
        report.pack
    );
}

#[test]
fn a_directory_that_is_not_an_install_is_rejected() {
    let temporary = tempfile::tempdir().expect("tempdir");
    let original = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(temporary.path()).expect("enter tempdir");
    let _restore = CurrentDirectory(original);
    fs::create_dir("empty").unwrap();
    assert!(de::import(Path::new("empty"), Path::new("local-assets/packs")).is_err());
}

#[test]
fn missing_native_siege_stone_is_rejected_before_pack_creation() {
    let temporary = tempfile::tempdir().unwrap();
    let original = std::env::current_dir().unwrap();
    std::env::set_current_dir(temporary.path()).unwrap();
    let _restore = CurrentDirectory(original);
    fixture::actors(Path::new("install"));
    fs::remove_file("install/resources/_common/drs/graphics/p_mangonel_x1.sld").unwrap();
    let error = de::import(Path::new("install"), Path::new("local-assets/packs"))
        .expect_err("native siege art is required");
    assert!(error.to_string().contains("p_mangonel_x1.sld"), "{error}");
    assert!(!Path::new("local-assets/packs").exists());
}

#[test]
fn missing_native_hero_portrait_is_rejected_before_pack_or_table_creation() {
    let temporary = tempfile::tempdir().unwrap();
    let original = std::env::current_dir().unwrap();
    std::env::set_current_dir(temporary.path()).unwrap();
    let _restore = CurrentDirectory(original);
    fixture::actors(Path::new("install"));
    fs::remove_file("install/widgetui/textures/ingame/units/432_50730.dds").unwrap();
    let error = de::import(Path::new("install"), Path::new("local-assets/packs"))
        .expect_err("native hero portrait is required");
    assert!(
        error.to_string().contains("missing sheet index 432"),
        "{error}"
    );
    assert!(!Path::new("local-assets/packs").exists());
    assert!(!Path::new("local-assets/de-table.md").exists());
}

#[test]
fn partial_native_siege_rotation_is_rejected_before_pack_creation() {
    let temporary = tempfile::tempdir().unwrap();
    let original = std::env::current_dir().unwrap();
    std::env::set_current_dir(temporary.path()).unwrap();
    let _restore = CurrentDirectory(original);
    fixture::actors(Path::new("install"));
    let cell = sld();
    let mut bytes = cell[..16].to_vec();
    bytes[6..8].copy_from_slice(&29_u16.to_le_bytes());
    for _ in 0..29 {
        bytes.extend_from_slice(&cell[16..]);
    }
    fs::write(
        "install/resources/_common/drs/graphics/p_mangonel_x1.sld",
        bytes,
    )
    .unwrap();
    assert!(de::import(Path::new("install"), Path::new("local-assets/packs")).is_err());
    assert!(!Path::new("local-assets/packs").exists());
}

#[test]
fn missing_native_hero_pose_is_rejected_before_pack_creation() {
    let temporary = tempfile::tempdir().expect("tempdir");
    let original = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(temporary.path()).expect("enter tempdir");
    let _restore = CurrentDirectory(original);
    fixture::actors(Path::new("install"));
    let graphic = aoe_assets::catalog::units::SPRITES
        [aoe_assets::catalog::units::Pose::GeneralAttack as usize]
        .id
        - 200_000;
    let file = format!("synthetic_{graphic}_x1.sld");
    fs::remove_file(Path::new("install/resources/_common/drs/graphics").join(&file)).unwrap();
    let error = de::import(Path::new("install"), Path::new("local-assets/packs"))
        .expect_err("hero attack is required");
    assert!(
        error.to_string().contains(file.trim_end_matches(".sld")),
        "{error}"
    );
    assert!(!Path::new("local-assets/packs").exists());
}

#[test]
fn zero_frame_sprite_is_rejected_before_pack_or_table_creation() {
    let temporary = tempfile::tempdir().expect("tempdir");
    let original = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(temporary.path()).expect("enter tempdir");
    let _restore = CurrentDirectory(original);
    let graphics = Path::new("install/resources/_common/drs/graphics");
    fs::create_dir_all(graphics).unwrap();
    fixture::actors(Path::new("install"));
    fs::write(
        graphics.join("b_dark_house_age1_x1.sld"),
        [
            0x53, 0x4c, 0x44, 0x58, 4, 0, 0, 0, 0, 0, 0x10, 0, 0xff, 0, 0, 0,
        ],
    )
    .unwrap();
    let error = de::import(Path::new("install"), Path::new("local-assets/packs"))
        .expect_err("zero-frame sprite must be rejected");
    let message = error.to_string();
    assert!(
        message.contains("b_dark_house_age1_x1.sld") && message.contains("zero frames"),
        "{message}"
    );
    assert!(!Path::new("local-assets/packs").exists());
    assert!(!Path::new("local-assets/de-table.md").exists());
}

/// Run with `make test-assets-de [DE_DIR=<AoE2DE root>]`. Skipped in ordinary unit tests.
#[test]
fn real_house_decodes_with_plausible_dimensions() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        eprintln!("AOE_DE_DIR unset: skipping the real-file test");
        return;
    };
    let path = Path::new(&root).join("resources/_common/drs/graphics/b_dark_house_age1_x1.sld");
    let frames = aoe_assets::sld::parse(&fs::read(path).unwrap()).expect("decodes");
    assert!(!frames.is_empty());
    let main = frames[0].main.as_ref().expect("main layer");
    assert!((100..=300).contains(&main.width) && (60..=200).contains(&main.height));
}

#[test]
fn real_de_building_catalog_retains_every_spawned_recipe() {
    let Ok(root) = std::env::var("AOE_DE_DIR") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let bytes = aoe_assets::dat::de_survey::inflate(
        &std::fs::read(root.join("resources/_common/dat/empires2_x2_p1.dat")).unwrap(),
    )
    .unwrap();
    let ids: Vec<_> = aoe_assets::catalog::GAMEPLAY_BUILDING_IDS
        .iter()
        .map(|&n| n as i16)
        .collect();
    let units = aoe_assets::dat::de_units::find(&bytes, &ids).unwrap();
    for id in ids.into_iter().filter(|id| *id < 605 || *id > 610) {
        assert!(units[&id].building.is_some(), "building {id}");
    }
    let catalog = de::buildings::resolve(&root).unwrap();
    assert_eq!(catalog.recipes.len(), aoe_assets::catalog::MAX_COMPOSITIONS);
    // Town Center slices share the building origin; gate towers are displaced.
    for id in [109, 71, 141] {
        let tc = catalog.recipes.iter().find(|b| b.unit_id == id).unwrap();
        assert!(tc.parts.len() >= 4, "Town Center {id}");
        assert!(tc.parts.iter().all(|p| p.misplacement == [0.0; 2]), "{id}");
    }
    for (id, expected) in [(487, [[72, -36], [-72, 36]]), (490, [[-72, -36], [72, 36]])] {
        let gate = catalog.recipes.iter().find(|b| b.unit_id == id).unwrap();
        let corners: Vec<_> = gate
            .parts
            .iter()
            .filter(|part| part.source.contains("_corner_"))
            .map(|part| part.offset)
            .collect();
        assert_eq!(corners, expected, "gate {id} corner offsets");
    }
    let trap = catalog.recipes.iter().find(|b| b.unit_id == 199).unwrap();
    assert!(
        trap.parts
            .iter()
            .any(|p| p.source.ends_with("fish_trap_x1.sld"))
    );
    assert!(
        trap.parts
            .iter()
            .any(|p| p.source.ends_with("fish_trap_underwater_x1.sld"))
    );
    let mut counts = std::collections::BTreeMap::new();
    for source in &catalog.sources {
        let path = root
            .join("resources/_common/drs/graphics")
            .join(source.trim_start_matches("de/"));
        let mut stream = aoe_assets::sld::Stream::new(fs::read(path).unwrap()).unwrap();
        assert!(!stream.is_empty());
        for i in 0..stream.len() {
            stream.frame(i).unwrap();
        }
        counts.insert(source, stream.len());
    }
    for b in catalog
        .recipes
        .iter()
        .filter(|b| aoe_assets::catalog::GAMEPLAY_BUILDING_IDS.contains(&b.unit_id))
    {
        for p in b
            .parts
            .iter()
            .chain(&b.construction)
            .chain(b.states.iter().flat_map(|s| &s.parts))
            .chain(b.damage.iter().flat_map(|d| &d.parts))
            .filter(|p| p.available && !p.source.starts_with("de/particles/"))
        {
            assert!(
                counts[&p.source] >= usize::from(p.frames) * usize::from(p.angles),
                "{}",
                p.source
            );
        }
    }
    eprintln!(
        "BUILDING_INVENTORY sources={} cells={}",
        counts.len(),
        counts.values().sum::<usize>()
    );
}

#[test]
fn real_de_building_damage_keeps_native_fires_after_an_age_upgrade() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let recipes = de::buildings::resolve(Path::new(&root)).unwrap().recipes;
    for id in [109, 71, 141, 142, 465, 20] {
        let building = recipes
            .iter()
            .find(|building| building.unit_id == id)
            .unwrap();
        let severe = building
            .damage
            .iter()
            .find(|state| state.damage_percent == 75)
            .unwrap();
        assert!(
            severe.parts.iter().any(|part| part.available
                && part.source.starts_with("de/particles/")
                && part.frames > 1
                && part.frame_rate > 0.0),
            "missing native fire for building {id}"
        );
    }
}

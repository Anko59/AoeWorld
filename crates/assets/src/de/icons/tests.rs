use super::*;

#[test]
fn de_icon_inventory_handles_native_case_and_rejects_ambiguous_indices() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("012_50730.DDS"), []).unwrap();
    fs::write(root.path().join("103_50730.dds"), []).unwrap();
    fs::write(root.path().join("012_other.dds"), []).unwrap();
    let files = inventory(root.path()).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[&12].file_name().unwrap(), "012_50730.DDS");
    fs::write(root.path().join("12_50730.dds"), []).unwrap();
    assert!(inventory(root.path()).is_err());
}

#[test]
fn owner_review_imported_rosters_use_dat_sheet_indices_for_train_icons() {
    let install = tempfile::tempdir().unwrap();
    let sheet = install.path().join("widgetui/textures/ingame/units");
    fs::create_dir_all(&sheet).unwrap();
    fs::write(sheet.join("041_50730.DDS"), b"reviewed icon source").unwrap();
    let mut hasher = blake3::Hasher::new();
    let icons = resolve_imported(
        install.path(),
        BTreeMap::from([(8, 41), (530, 41)]),
        &mut hasher,
    )
    .unwrap();
    assert_eq!(icons.units, [(8, 41), (530, 41)]);
    let refs = icons.refs();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].id, "de/interface/41.dds");
    assert!(icons.technologies.is_empty());
}

#[test]
fn de_icon_catalog_uses_only_the_exact_unit_sheet_cell() {
    let hash = "a".repeat(64);
    let manifest: crate::pack::Manifest = serde_json::from_value(serde_json::json!({
        "version":1, "converter":"synthetic", "input_hash":hash,
        "pages":[{"color":"color-000.png", "color_hash":hash,
            "player":"player-000.png", "player_hash":hash,
            "shadow":"shadow-000.png", "shadow_hash":hash,
            "outline":"outline-000.png", "outline_hash":hash,
            "width":2048,"height":2048}],
        "frames":[{"source":"de/interface/12.dds", "source_hash":hash,
            "frame":0,"page":0,"x":1,"y":2,"width":256,"height":256,
            "anchor_x":0,"anchor_y":0,"native":null}],
        "chunks":[],"terrains":[],"buildings":[],"building_data":"00"
    }))
    .unwrap();
    let icons = catalog(&manifest, &[(473, 12)], &[]).unwrap();
    let art = &icons.units[&473];
    assert_eq!(
        (&art.page, art.x, art.y, art.width),
        (&"color-000.png".to_owned(), 1, 2, 256)
    );
    assert!(catalog(&manifest, &[(567, 72)], &[]).is_err());
    let mut both = manifest.clone();
    let mut technology = both.frames[0].clone();
    technology.source = "de/interface/tech/12.dds".into();
    technology.x = 300;
    both.frames.push(technology);
    let icons = catalog(&both, &[(473, 12)], &[(103, 12)]).unwrap();
    assert_eq!(icons.units[&473].x, 1);
    assert_eq!(icons.technologies[&103].x, 300);
    assert!(catalog(&manifest, &[], &[(103, 12)]).is_err());
    let mut invalid = manifest;
    invalid.frames[0].page = 10;
    assert!(catalog(&invalid, &[(473, 12)], &[]).is_err());
}

#[test]
fn de_tech_inventory_uses_numeric_prefix_and_rejects_ambiguous_indices() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("032_synthetic_age.DDS"), []).unwrap();
    fs::write(root.path().join("not-an-index.dds"), []).unwrap();
    fs::write(root.path().join("033_synthetic.txt"), []).unwrap();
    let files = named_inventory(root.path(), None).unwrap();
    assert_eq!(files.len(), 1);
    assert!(files.contains_key(&32));
    fs::write(root.path().join("32_duplicate.dds"), []).unwrap();
    assert!(named_inventory(root.path(), None).is_err());
}

#[test]
fn de_icon_dimensions_are_bounded_before_texture_decode() {
    let mut bytes = vec![0; 128];
    bytes[12..16].copy_from_slice(&4096_u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&4096_u32.to_le_bytes());
    let error = decode(&bytes).err().expect("oversized icon must fail");
    assert!(error.to_string().contains("icon dimensions"));
}

/// Needs the owner's DE install (`AOE_DE_DIR`); skipped without it.
#[test]
fn real_naval_and_land_research_and_unit_icons_resolve() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let root = std::path::Path::new(&root);
    let dat = read_bounded(&root.join("resources/_common/dat/empires2_x2_p1.dat")).unwrap();
    let dat = crate::dat::de_survey::inflate(&dat).unwrap();
    let techs = crate::dat::de_survey::technology_icons(&dat).unwrap();
    assert_eq!(
        techs.len(),
        536,
        "every researchable DAT technology has art"
    );
    assert_eq!(
        techs
            .iter()
            .map(|&(id, _)| id)
            .collect::<BTreeSet<_>>()
            .len(),
        techs.len(),
        "two technologies must not share a catalog key"
    );
    assert!(techs.contains(&(321, 5)), "Sappers");
    assert!(techs.contains(&(322, 61)), "Murder Holes");
    let count = |id| techs.iter().filter(|&&(tech, _)| tech == id).count();
    for id in [
        906, 65, 374, 375, 373, 908, 907, 909, 910, 35, 905, 244, 376, 47, 218, 236, 239, 320, 321,
        322,
    ] {
        assert_eq!(count(id), 1, "tech {id}");
    }
    let selected = unit_catalog::resolve(root).unwrap();
    let icons = resolve(root, &selected, &mut blake3::Hasher::new()).unwrap();
    for id in [
        321, 322, 1173, 64, 1452, 1162, 1165, 1161, 1167, 1013, 1014, 1012,
    ] {
        assert!(
            icons.technologies.iter().any(|&(tech, _)| tech == id),
            "tech {id} keeps its icon"
        );
    }
    for (role, id) in MANAGER_ICONS {
        assert!(
            icons.units.iter().any(|&(unit, _)| unit == id),
            "{role} has no icon in the install"
        );
    }
}

#[test]
fn every_manager_and_seat_wears_an_icon_no_other_unit_wears() {
    let roster = include_str!("../../../../../web/interface/menu/units.js");
    let data = roster.split_once("export default ").unwrap().1;
    let rows: Vec<Vec<serde_json::Value>> =
        serde_json::from_str(data.trim_end().strip_suffix(';').unwrap()).unwrap();
    let table = include_str!("../../../../../web/interface/menu/manager-icons.js");
    let data = table.split_once("export default ").unwrap().1;
    let icons: BTreeMap<String, i16> =
        serde_json::from_str(data.trim_end().strip_suffix(';').unwrap()).unwrap();
    let packed = MANAGER_ICONS.map(|(role, unit)| (role.to_owned(), unit));
    assert_eq!(
        icons,
        BTreeMap::from(packed),
        "the browser draws what is packed"
    );
    // The roster leaves the portrait of exactly the managers to their table.
    let managers: BTreeSet<_> = rows
        .iter()
        .filter(|row| row[3].is_null())
        .map(|row| row[1].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(icons.keys().cloned().collect::<BTreeSet<_>>(), managers);
    let picked: BTreeSet<_> = icons.values().map(|&id| i64::from(id)).collect();
    assert_eq!(picked.len(), icons.len(), "two roles share an icon");
    for row in &rows {
        if let Some(id) = row[3].as_i64() {
            assert!(!picked.contains(&id), "{} wears a manager's icon", row[1]);
        }
    }
}

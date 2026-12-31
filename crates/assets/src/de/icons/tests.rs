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
fn de_icon_dimensions_are_bounded_before_texture_decode() {
    let mut bytes = vec![0; 128];
    bytes[12..16].copy_from_slice(&4096_u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&4096_u32.to_le_bytes());
    let error = decode(&bytes).err().expect("oversized icon must fail");
    assert!(error.to_string().contains("icon dimensions"));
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
    let hero = aoe_core::stock_general_portrait().unwrap();
    assert!(
        !icons.values().any(|&id| id == hero),
        "the stock General needs his own hero"
    );
    let picked: BTreeSet<_> = icons
        .values()
        .copied()
        .chain([hero])
        .map(i64::from)
        .collect();
    assert_eq!(picked.len(), icons.len() + 1, "two roles share an icon");
    for row in &rows {
        if let Some(id) = row[3].as_i64() {
            assert!(!picked.contains(&id), "{} wears a manager's icon", row[1]);
        }
    }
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

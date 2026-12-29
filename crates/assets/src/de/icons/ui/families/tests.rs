use super::*;

#[test]
fn an_unknown_hud_style_is_refused() {
    let json = br#"{"civilization_list":[{"internal_name":"X","hud_style":"CivMars"}]}"#;
    assert!(family_map(json).is_err());
    let json = br#"{"civilization_list":[{"internal_name":"X","hud_style":"West"}]}"#;
    assert!(family_map(json).is_err());
}

/// Needs the owner's DE install (`AOE_DE_DIR`); skipped without it.
#[test]
fn real_de_building_theme_sources_decode_and_civilisations_have_families() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let root = Path::new(&root);
    let mut hash = blake3::Hasher::new();
    let map = civilisation_families(root, &mut hash).unwrap();
    for (civ, family) in [
        ("Byzantines", "MEDI"),
        ("Mongols", "NOMAD"),
        ("Malians", "AFRI"),
        ("Britons", "WEST"),
        ("Chinese", "ASIA"),
        ("Vikings", "NORD"),
    ] {
        assert_eq!(map[civ], family, "{civ}");
    }
    let mut sources = BTreeMap::new();
    add_theme(&mut sources, &root.join("widgetui/textures"));
    for source in sources.values() {
        let bytes = read_bounded(&source.path).unwrap();
        let planes = frame(source, &bytes).unwrap_or_else(|error| panic!("{}: {error}", source.id));
        if super::super::nine::Kind::of_id(&source.id).is_some() {
            assert_eq!((planes.width, planes.height), (192, 192), "{}", source.id);
        }
        assert!(
            planes.width <= 2048 && planes.height <= 2048,
            "{}",
            source.id
        );
    }
}

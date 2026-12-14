use super::*;

fn themed_roles() -> BTreeSet<String> {
    let mut sources = BTreeMap::new();
    add_theme(&mut sources, Path::new("private/textures"));
    sources
        .into_values()
        .flat_map(|source| source.roles)
        .filter_map(|role| match role {
            Role::Themed(name) => Some(name),
            _ => None,
        })
        .collect()
}

#[test]
fn every_family_has_its_panels_and_eight_shields() {
    let roles = themed_roles();
    for family in FAMILIES {
        for piece in [
            "topbar",
            "resource-panel",
            "menu-panel",
            "parchment",
            "stone",
        ] {
            assert!(
                roles.contains(&format!("{family}-{piece}")),
                "{family}-{piece}"
            );
        }
        for age in AGES {
            for suffix in ["", "-hover"] {
                let role = format!("{family}-shield-{age}{suffix}");
                assert!(roles.contains(&role), "{role}");
            }
        }
    }
}

#[test]
fn only_the_antiquity_families_lack_the_table() {
    let roles = themed_roles();
    let without: Vec<_> = FAMILIES
        .iter()
        .filter(|family| !roles.contains(&format!("{family}-table")))
        .collect();
    assert_eq!(without, ANTIQUITY.iter().collect::<Vec<_>>());
}

#[test]
fn antiquity_shields_read_the_antiquity_age_files() {
    let mut sources = BTreeMap::new();
    add_theme(&mut sources, Path::new("private/textures"));
    assert!(sources.contains_key("de/interface/panels/GREEK/shield_archaic_age_greek_normal.png"));
    assert!(
        sources.contains_key("de/interface/panels/PURU/shield_ant_imperial_age_puru_hover.png")
    );
    assert!(sources.contains_key("de/interface/panels/WEST/shield_castle_age_west_normal.png"));
}

#[test]
fn shared_pieces_are_all_named() {
    let roles = themed_roles();
    let mut want: Vec<String> = [
        "plank-normal",
        "plank-hover",
        "plank-active",
        "plank-disabled",
        "close",
        "close-hover",
        "check-on",
        "check-off",
        "slip",
        "parchment-large",
        "header-ornament",
        "tier-gold",
        "tier-silver",
        "tier-bronze",
        "loading-bar",
    ]
    .map(String::from)
    .into();
    want.extend(
        MENU_ICONS
            .iter()
            .flat_map(|n| [format!("icon-{n}"), format!("icon-{n}-hover")]),
    );
    want.extend(STAT_ICONS.iter().map(|n| format!("stat-{n}")));
    want.extend(PLAYER_COLOURS.iter().map(|c| format!("banner-{c}")));
    for role in want {
        assert!(roles.contains(&role), "{role}");
    }
}

#[test]
fn the_west_sources_keep_their_bottom_menu_roles() {
    let mut sources = BTreeMap::new();
    add(
        &mut sources,
        "de/interface/panels/WEST/topbar.png".into(),
        "x".into(),
        Role::Panel("western-top"),
    );
    add_theme(&mut sources, Path::new("private/textures"));
    let roles = &sources["de/interface/panels/WEST/topbar.png"].roles;
    assert!(
        roles
            .iter()
            .any(|r| matches!(r, Role::Panel("western-top")))
    );
    assert!(
        roles
            .iter()
            .any(|r| matches!(r, Role::Themed(n) if n == "WEST-topbar"))
    );
}

#[test]
fn hud_styles_map_to_families() {
    let json = br#"{"civilization_list":[
        {"internal_name":"Byzantines","hud_style":"CivMedi"},
        {"internal_name":"Mongols","hud_style":"CivNomad"},
        {"internal_name":"Malians","hud_style":"CivAfri"},
        {"internal_name":"Athenians","hud_style":"CivGreek"}]}"#;
    let map = family_map(json).unwrap();
    assert_eq!(map["Byzantines"], "MEDI");
    assert_eq!(map["Mongols"], "NOMAD");
    assert_eq!(map["Malians"], "AFRI");
    assert_eq!(map["Athenians"], "GREEK");
}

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

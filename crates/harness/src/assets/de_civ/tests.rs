use super::*;

#[test]
fn game_tree_keeps_disabled_nodes_and_upgrade_links() {
    let tree: Tree = serde_json::from_value(json!({
        "civ_id": "EXAMPLE",
        "civ_techs_buildings": [],
        "civ_techs_units": [
            {"Name": "Synthetic scout", "Name String ID": 900, "Node ID": 17,
             "Node Type": "UnitUpgrade", "Use Type": "Unit", "Node Status": "NotAvailable",
             "Age ID": 3, "Building ID": 12, "Link ID": 16, "Trigger Tech ID": 23},
            {"Name": "Synthetic inspector", "Node ID": 17,
             "Node Type": "Research", "Use Type": "Tech", "Node Status": "ResearchedCompleted"}
        ]
    }))
    .unwrap();
    let labels = BTreeMap::from([(900, "Localised scout")]);
    let nodes = game_pack::tree_view(&tree, &labels).unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].name, "Localised scout");
    assert!(!nodes[0].available);
    assert_eq!(nodes[0].trigger_tech, Some(23));
    assert_eq!(nodes[0].link, Some(16));
    assert!(nodes[1].available);
    assert_ne!(nodes[0].kind, nodes[1].kind);
}

#[test]
fn game_import_decodes_bonus_text_and_checks_emblem_path() {
    assert_eq!(
        game_pack::bonus_text(r"Skill &amp; training\n<b>Team Bonus:<b>\nFaster work"),
        "Skill & training\nTeam Bonus:\nFaster work"
    );
    assert_eq!(
        game_pack::emblem_name("/resources/civ_emblems/example.png").unwrap(),
        "example.png"
    );
    for invalid in [
        "/resources/civ_emblems/../outside.png",
        "/tmp/example.png",
        "/resources/civ_emblems/example.svg",
    ] {
        assert!(game_pack::emblem_name(invalid).is_err());
    }
}

#[test]
fn game_import_rounds_finite_stats_and_reads_only_enabled_stockpile_costs() {
    use aoe_assets::dat::Cost;
    let costs = [
        Cost {
            resource: 3,
            amount: 13,
            enabled: 1,
        },
        Cost {
            resource: 2,
            amount: 19,
            enabled: 1,
        },
        Cost {
            resource: 0,
            amount: 25,
            enabled: 0,
        },
    ];
    let cost = game_pack::stockpile(costs).unwrap();
    assert_eq!(
        (cost.food, cost.wood, cost.stone, cost.gold),
        (0, 0, 19, 13)
    );
    assert_eq!(game_pack::hundredths(1.375).unwrap(), 138);
    assert_eq!(game_pack::hundredths(-0.375).unwrap(), -38);
    assert!(game_pack::hundredths(f32::INFINITY).is_err());
    assert!(game_pack::hundredths(f32::MAX).is_err());
}

#[test]
fn effective_unique_nodes_include_variants_but_exclude_unavailable_nodes() {
    let tree: Tree = serde_json::from_value(json!({
        "civ_id": "SAMPLE",
        "civ_techs_buildings": [],
        "civ_techs_units": [
            {"Node ID": 9, "Node Type": "UniqueUnit", "Use Type": "Unit", "Node Status": "ResearchRequired"},
            {"Node ID": 3, "Node Type": "UniqueUnit", "Use Type": "Unit", "Node Status": "NotAvailable"},
            {"Node ID": 4, "Node Type": "UniqueTech", "Use Type": "Tech", "Node Status": "ResearchedCompleted"},
            {"Node ID": 5, "Node Type": "Unit", "Use Type": "Unit", "Node Status": "ResearchedCompleted"}
        ]
    })).unwrap();
    assert_eq!(tree.unique("UniqueUnit"), BTreeSet::from([9]));
    assert_eq!(tree.unique("UniqueTech"), BTreeSet::from([4]));
}

#[test]
fn bonus_census_counts_each_effect_once_per_opcode_within_a_civ() {
    let fx = Effect {
        name: "Synthetic".into(),
        commands: vec![(4, -1, 7, 9, 1.0), (4, -1, 8, 9, 1.0), (99, -1, -1, 0, 0.0)],
    };
    let mut coverage = Counters::default();
    tally(&mut coverage, [&fx, &fx]);
    assert_eq!(coverage[&4], 2); // the caller passes two civ/effect pairs
    assert_eq!(coverage[&99], 2); // retain unfamiliar opcode
}

#[test]
fn research_state_distinguishes_automatic_enabling_from_a_manual_queue() {
    let mut techs: Vec<Tech> = (0..3)
        .map(|_| Tech {
            name: String::new(),
            civ: -1,
            requires: vec![],
            required_count: 0,
            cost: [aoe_assets::dat::Cost {
                resource: -1,
                amount: 0,
                enabled: 0,
            }; 3],
            full_tech_mode: 0,
            language_name: -1,
            language_description: -1,
            effect: 0,
            kind: 0,
            icon: -1,
            repeatable: 0,
            locations: vec![],
        })
        .collect();
    techs[1].locations.push(aoe_assets::dat::de_civ::Location {
        building: 5,
        time: 4,
        button: 3,
        hotkey: 2,
    });
    let tree = Effect {
        name: "Synthetic".into(),
        commands: vec![
            (18, 0, 12, -1, 1.0),
            (8, 1, 12, -1, 1.0),
            (8, 2, 12, -1, 2.0),
        ],
    };
    assert_eq!(auto_grants(&techs, Some(&tree)), BTreeSet::from([0, 2]));
}

#[test]
fn the_starting_town_center_annex_satisfies_a_lone_native_prerequisite() {
    let mut tech = Tech {
        name: String::new(),
        civ: 1,
        requires: vec![307, -1, -1, -1, -1, -1],
        required_count: 1,
        cost: [aoe_assets::dat::Cost {
            resource: -1,
            amount: 0,
            enabled: 0,
        }; 3],
        full_tech_mode: 0,
        language_name: -1,
        language_description: -1,
        effect: 0,
        kind: 0,
        icon: -1,
        repeatable: 1,
        locations: vec![],
    };
    assert_eq!(game_pack::passive_age(&tech), Some(0));

    tech.requires = vec![639, 307];
    tech.required_count = 2;
    assert_eq!(game_pack::passive_age(&tech), Some(0));

    tech.requires = vec![20, 307];
    assert_eq!(game_pack::passive_age(&tech), None);

    tech.requires = vec![639];
    tech.required_count = 1;
    assert_eq!(game_pack::passive_age(&tech), None);
}

fn hidden_tech(civ: i16, requires: Vec<i16>) -> Tech {
    Tech {
        name: String::new(),
        civ,
        required_count: requires.len() as _,
        requires,
        cost: [aoe_assets::dat::Cost {
            resource: -1,
            amount: 0,
            enabled: 0,
        }; 3],
        full_tech_mode: 0,
        language_name: -1,
        language_description: -1,
        effect: 0,
        kind: 0,
        icon: -1,
        repeatable: 0,
        locations: vec![],
    }
}

#[test]
fn a_hidden_bonus_with_an_unknown_trigger_is_found_as_unplaced() {
    let techs = [
        hidden_tech(4, vec![]),    // starts with the match
        hidden_tech(4, vec![102]), // starts with an age
        hidden_tech(4, vec![639]),
        hidden_tech(5, vec![639]), // another civilisation's
        hidden_tech(-1, vec![639]),
        hidden_tech(-1, vec![639]),
    ];
    let tree = granting(&[5]);
    let found = dropped::unplaced(&techs, &[], 4, Some(&tree), None);
    assert_eq!(found, BTreeSet::from([2, 5]));
}

fn granting(techs: &[i16]) -> Effect {
    Effect {
        name: "Synthetic".into(),
        commands: techs.iter().map(|&id| (8, id, 12, -1, 2.0)).collect(),
    }
}

#[test]
fn only_the_grants_of_the_tree_are_followed() {
    let effects = [
        granting(&[]),
        granting(&[2]),
        granting(&[3]),
        granting(&[1]),
    ];
    let mut techs = [
        hidden_tech(4, vec![]),  // a bonus from the start that grants 2
        hidden_tech(-1, vec![]), // granted by the tree
        hidden_tech(-1, vec![]), // grants 3
        hidden_tech(-1, vec![]), // grants what the tree has granted already
        hidden_tech(-1, vec![]), // granted by the team bonus
        hidden_tech(-1, vec![]), // nobody grants it
    ];
    techs[0].effect = 1;
    techs[2].effect = 2;
    techs[3].effect = 3;
    let (tree, team) = (granting(&[1]), granting(&[4]));
    let found = dropped::unplaced(&techs, &effects, 4, Some(&tree), Some(&team));
    assert_eq!(found, BTreeSet::from([2, 3, 4]));
}

#[test]
fn the_import_says_what_it_leaves_out_and_what_has_no_reason() {
    use aoe_server::civilisations::{Dropped, Kind, Side, Source, What};
    let row = |attribute| Dropped {
        civilisation: "Northlanders".into(),
        technology: Some(1401),
        command: (4, 2999, -1, attribute, 1.0),
        kind: Some(Kind {
            source: Source::Technology,
            side: Side::Own,
            what: What::UnitAttribute(attribute),
        }),
    };
    let text = dropped::text(&[row(110), row(999)]);
    assert!(text.starts_with("The game leaves out 2 effects"));
    assert!(text.contains("Northlanders, technology 1401"));
    assert_eq!(text.matches("NO REASON GIVEN").count(), 1);
    let (_, public) = text.split_once("pass on only the ones below.\n").unwrap();
    assert!(!public.contains("Northlanders"));
    assert!(
        text.ends_with("Not on the reasoned list: Technology, Own: UnitAttribute(999) (1 times)\n")
    );
}

#[test]
fn resolves_bom_labels_without_requiring_a_label_for_hidden_research() {
    let strings = strings("\u{feff}// comments\r\n123 \"Example\"\r\n789 \"Other\"");
    assert_eq!(strings.get(&123), Some(&"Example"));
    assert_eq!(strings.get(&42), None);
}

#[test]
fn report_replaces_fixed_file_without_following_a_destination_symlink() {
    use std::os::unix::fs::symlink;
    let scratch = tempfile::tempdir().unwrap();
    let local = scratch.path().join("local-assets");
    fs::create_dir(&local).unwrap();
    let controlled = scratch.path().join("untouched");
    fs::write(&controlled, "original").unwrap();
    symlink(&controlled, local.join("de-civ-roster.json")).unwrap();
    write_report(scratch.path(), &json!({"synthetic": true})).unwrap();
    assert_eq!(fs::read_to_string(&controlled).unwrap(), "original");
    assert!(
        fs::read_to_string(local.join("de-civ-roster.json"))
            .unwrap()
            .contains("synthetic")
    );
}

#[test]
fn the_civilisation_emblem_uses_the_coloured_menu_shield() {
    fn shield(directory: &Path, colour: [u8; 4]) -> Vec<u8> {
        fs::create_dir_all(directory).unwrap();
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&colour).unwrap();
        writer.finish().unwrap();
        fs::write(directory.join("example.png"), &png).unwrap();
        png
    }

    let install = tempfile::tempdir().unwrap();
    let emblems = tempfile::tempdir().unwrap();
    let root = install.path();
    shield(
        &root.join("resources/_common/wpfg/resources/civ_emblems"),
        [20, 20, 20, 72],
    );
    let expected = shield(
        &root.join("widgetui/textures/menu/civs"),
        [200, 30, 50, 255],
    );
    let civilisation: CivInfo = serde_json::from_value(json!({
        "internal_name": "Example",
        "tech_tree_name": "EXAMPLE",
        "era": "base",
        "name_string_id": 1,
        "emblem_image_path": "/resources/civ_emblems/example.png"
    }))
    .unwrap();
    let imported = game_pack::import_emblem(root, emblems.path(), &civilisation).unwrap();
    assert_eq!(fs::read(emblems.path().join(imported)).unwrap(), expected);
}

#[test]
fn installed_far_portraits_cover_the_playable_civilisation_roster() {
    use aoe_assets::catalog::{
        civilisations::{CATALOGUE_FILE, CivilisationArt},
        interface::Interface,
    };
    use aoe_server::civilisations::CivilisationPack;

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets");
    let Ok(bytes) = std::fs::read(root.join("civilisations.json")) else {
        eprintln!("Private civilisation roster unavailable");
        return;
    };
    let roster: CivilisationPack = serde_json::from_slice(&bytes).unwrap();
    let mut matched = 0;
    for directory in std::fs::read_dir(root.join("packs"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = directory.path().join("civilisations");
        let Ok(bytes) = std::fs::read(path.join(CATALOGUE_FILE)) else {
            continue;
        };
        let art = CivilisationArt::decode(&bytes).unwrap();
        if art.dat_blake3 != roster.dat_blake3 {
            continue;
        }
        let bytes = std::fs::read(path.join("interface.json")).unwrap();
        let interface: Interface = serde_json::from_slice(&bytes).unwrap();
        let mut missing = Vec::new();
        let mut bindings = 0;
        for (civ, id, building) in roster.native_art_objects() {
            if building {
                continue;
            }
            bindings += 1;
            if !interface.units.get(&i32::from(id)).is_some_and(|icon| {
                icon.width > 0
                    && icon.height > 0
                    && u32::from(icon.x) + u32::from(icon.width) <= u32::from(icon.page_width)
                    && u32::from(icon.y) + u32::from(icon.height) <= u32::from(icon.page_height)
                    && path.join(&icon.page).is_file()
            }) {
                let civilisation = roster
                    .civilisations
                    .iter()
                    .find(|row| row.id == civ)
                    .unwrap();
                let unit = civilisation
                    .tree
                    .iter()
                    .find(|row| {
                        row.id == id && row.kind == aoe_server::civilisations::TreeKind::Unit
                    })
                    .unwrap();
                missing.push(format!("{} / {} (DAT {id})", civilisation.name, unit.name));
            }
        }
        assert!(
            missing.is_empty(),
            "{} missing portraits:\n{}",
            path.display(),
            missing.join("\n")
        );
        eprintln!(
            "Checked {bindings} imported unit bindings across {} civilisations",
            roster.civilisations.len()
        );
        matched += 1;
    }
    assert!(
        matched > 0,
        "the local roster has no matching installed civilisation art pack"
    );
}

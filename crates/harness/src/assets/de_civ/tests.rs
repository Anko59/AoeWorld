use super::*;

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

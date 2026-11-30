use super::*;
use aoe_simulation::Tech;
use std::collections::BTreeMap;

fn invented(id: u16, name: &str, can_research: bool) -> Civilisation {
    Civilisation {
        id,
        name: name.into(),
        era: "base".into(),
        emblem: format!("{}.png", "a".repeat(64)),
        description: "Team Bonus:\nFaster trading".into(),
        tree: vec![CivilisationTreeNode {
            id: 22,
            name: "Spinning".into(),
            kind: TreeKind::Tech,
            available: can_research,
            age: Some(1),
            building: Some(109),
            link: None,
            link_kind: None,
            trigger_tech: None,
            node_type: Some("Research".into()),
        }],
        objects: BTreeMap::new(),
        research: BTreeMap::new(),
    }
}

#[test]
fn selects_named_and_seeded_random_seats_in_canonical_order() {
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "b".repeat(64),
            civilisations: vec![
                invented(8, "Riverfolk", false),
                invented(3, "Northlanders", true),
            ],
        },
        std::path::PathBuf::new(),
    )
    .unwrap();
    let choices = [Some(8), Some(3), None, None];
    catalog.validate(Some(&choices), 4).unwrap();
    let selected = catalog.select(Some(&choices), 4, 1700);
    assert_eq!(selected, catalog.select(Some(&choices), 4, 1700));
    assert_eq!(selected[0].id(), 8);
    assert_eq!(selected[1].id(), 3);
    assert!(!selected[0].tech_available(Tech::Loom));
    assert!(selected[1].tech_available(Tech::Loom));
    assert_eq!(selected.len(), 4);
    assert!(catalog.validate(Some(&[Some(9)]), 1).is_err());
    assert!(catalog.validate(Some(&choices), 3).is_err());
}

#[test]
fn projects_counted_native_prerequisites_onto_supported_techs() {
    let row = NativeResearch {
        cost: Default::default(),
        locations: vec![],
        prerequisites: vec![101, 202, 9000],
        required_count: 2,
    };
    let requirement = compile::projected_prerequisites(&row).unwrap();
    assert_eq!(
        requirement.technologies,
        Tech::FeudalAge.bit() | Tech::DoubleBitAxe.bit()
    );
    assert_eq!(requirement.required, 1);
}

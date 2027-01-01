use super::*;
use crate::civilisations::imported::{built_in_tech, prerequisites};
use aoe_simulation::{BrowserContent, BuildingKind, Stockpile, Tech, browser_content_for};
use std::collections::BTreeMap;

mod blast;
mod missiles;
mod passive;
mod traits;

fn catalog_for(civilisations: Vec<Civilisation>) -> Catalog {
    Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations,
        },
        Default::default(),
    )
    .unwrap()
}

fn invented(id: u16, name: &str, can_research: bool) -> Civilisation {
    Civilisation {
        id,
        name: name.into(),
        era: "base".into(),
        emblem: format!("{}.png", "a".repeat(64)),
        description: "Team Bonus:\nFaster trading".into(),
        starting_scout_id: None,
        tree: {
            let loom = CivilisationTreeNode {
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
            };
            let site = |id, name: &str| CivilisationTreeNode {
                id,
                name: name.to_owned(),
                kind: TreeKind::Building,
                available: true,
                building: None,
                node_type: None,
                ..loom.clone()
            };
            vec![site(82, "Castle"), site(109, "Town Center"), loom]
        },
        objects: BTreeMap::new(),
        research: BTreeMap::new(),
        passive: Vec::new(),
        team: Vec::new(),
        age_passive: Default::default(),
    }
}

#[test]
fn projects_counted_native_prerequisites_onto_supported_techs() {
    let row = NativeResearch {
        commands: vec![],
        cost: Default::default(),
        locations: vec![],
        prerequisites: vec![101, 202, 9000],
        required_count: 2,
    };
    let requirement = prerequisites(&row, built_in_tech).unwrap();
    assert_eq!(
        requirement.technologies,
        Tech::FeudalAge.bit() | Tech::DoubleBitAxe.bit()
    );
    assert_eq!(requirement.required, 2);

    let row = NativeResearch {
        commands: vec![],
        required_count: 1,
        ..row
    };
    assert_eq!(prerequisites(&row, built_in_tech).unwrap().required, 1);
}

mod homelands;
mod imported;
mod manager_titles;
mod prices;
mod production;
mod research;
mod roster_import;
mod team;
mod throughput;

fn with_loom(mut civ: Civilisation) -> Civilisation {
    civ.tree.push(imported::unit(83, "Villager", 1, None, None));
    civ.objects.insert(
        83,
        NativeObject {
            locations: vec![NativeLocation {
                building: 109,
                seconds: aoe_simulation::VILLAGE_RULES.villager_training_seconds as i16,
                button: 1,
            }],
            ..imported::row(25)
        },
    );
    civ.research.insert(
        22,
        NativeResearch {
            commands: vec![(4, 83, -1, 0, 10.)],
            locations: vec![NativeLocation {
                building: 109,
                seconds: aoe_simulation::TECH_RULES[Tech::Loom as usize].seconds as i16,
                button: 2,
            }],
            cost: Stockpile::default(),
            prerequisites: vec![],
            required_count: 0,
        },
    );
    civ
}

#[test]
fn study_material_excludes_private_catalogue_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.json");
    let pack = CivilisationPack {
        dat_blake3: "b".repeat(64),
        civilisations: vec![
            invented(8, "Riverfolk", false),
            with_loom(invented(3, "Northlanders", true)),
        ],
    };
    std::fs::write(&path, serde_json::to_vec(&pack).unwrap()).unwrap();
    let trees = study_trees(&path).unwrap();
    assert_eq!(trees.len(), 2);
    assert!(trees["Riverfolk"].starts_with("8 base"));
    assert!(trees["Northlanders"].contains("Loom"));
    for tree in trees.values() {
        assert!(!tree.contains(&pack.dat_blake3));
        assert!(!tree.contains(".png"));
        assert!(!tree.contains("Faster trading"));
    }
}

fn with_castle_age(mut civ: Civilisation) -> Civilisation {
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let public = &mut pack.civilisations[0];
    for id in [101, 102] {
        let node = public
            .tree
            .iter()
            .find(|row| row.kind == TreeKind::Tech && row.id == id)
            .unwrap();
        civ.tree.push(node.clone());
        civ.research
            .insert(id, public.research.remove(&id).unwrap());
    }
    civ
}

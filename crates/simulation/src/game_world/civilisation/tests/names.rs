use super::*;
use crate::Age;
use crate::civilisation::{CivilisationRules, ImportedResearch, ResearchBaseline, UnitBinding};
use aoe_core::Seed;
use aoe_core::WorldConfig;

#[test]
fn a_name_is_spelled_like_an_identifier() {
    assert_eq!(key("Man-at-Arms"), "ManAtArms");
    assert_eq!(key("elite test bow'man"), "EliteTestBowman");
}

#[test]
fn a_civilisations_research_and_the_standard_roster_are_named() {
    let config = WorldConfig::new(100, 100, Seed(3)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let card = Tech::from_imported_slot(1).unwrap();
    let mut rules = CivilisationRules::new(1);
    rules.add_imported_research(
        card,
        ImportedResearch {
            native_id: 9001,
            name: "Bog lore".into(),
            site: BuildingKind::Castle,
            age: Age::Castle,
            baseline: ResearchBaseline {
                cost: Default::default(),
                seconds: 5,
                requirement: None,
            },
            upgrades: vec![],
        },
    );
    let brought = UnitKind::from_imported_land(0).unwrap();
    rules.bind_unit(
        brought,
        UnitBinding {
            name: "Bog hunter".into(),
            native_id: 9002,
            class: 0,
            age: Age::Castle,
            counted: None,
            required: None,
            sites: vec![],
            buttons: vec![],
        },
    );
    world.set_civilisation_rules(PlayerId(0), rules).unwrap();
    assert_eq!(world.technology_name(PlayerId(0), card), "BogLore");
    assert_eq!(world.technology_name(PlayerId(0), Tech::Loom), "Loom");
    let names = world.kind_names();
    assert_eq!(names.unit(brought), "BogHunter");
    assert!(names.is_civilisation_unit("BogHunter"));
    assert_eq!(names.unit(UnitKind::ManAtArms), "ManAtArms");
    assert!(!names.is_civilisation_unit("ManAtArms"));
    assert_eq!(names.building(BuildingKind::Castle), "Castle");
}

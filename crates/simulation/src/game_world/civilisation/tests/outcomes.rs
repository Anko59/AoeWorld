use super::*;
use crate::civilisations::{CivilisationPack, bindings, imported::Slots};

fn public() -> CivilisationPack {
    serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap()
}

fn id(tech: Tech) -> u16 {
    bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1
}

#[test]
fn public_commands_reach_each_actor_once_per_command() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let monk = civ
        .tree
        .iter()
        .find(|node| node.name == "Monk")
        .unwrap()
        .clone();
    civ.tree.push(monk);
    let tech = Tech::Illumination;
    for (count, strength) in [(1, 20000), (2, 40000)] {
        civ.research.get_mut(&id(tech)).unwrap().commands = vec![(5, 125, -1, 10, 2.); count];
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(
            rules.targeted_ability(tech, tech.bit(), Some(UnitKind::Monk), None),
            Some(strength)
        );
    }
}

#[test]
fn public_commands_reach_fractional_fishing_rates_and_lock_exclusive_services() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research.get_mut(&id(Tech::Gillnets)).unwrap().commands = vec![(5, 13, -1, 13, 1.005)];
    let mut rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Gillnets));
    assert!(rules.spies_service());
    rules.exclude_pair(Tech::Spies, Tech::Loom);
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    world.complete_research(owner, Tech::Gillnets, &mut Vec::new());
    assert_eq!(world.fishing_ship_permyriad(owner), 10050);
    world.complete_research(owner, Tech::Spies, &mut Vec::new());
    world.complete_research(owner, Tech::Loom, &mut Vec::new());
    assert!(world.has_researched(owner, Tech::Spies));
    assert!(!world.has_researched(owner, Tech::Loom));
}

#[test]
fn public_commands_reach_small_hp_changes_but_ignore_identity_assignments() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    let castle = civ
        .tree
        .iter()
        .find(|node| node.name == "Castle")
        .unwrap()
        .id as i16;
    let initial = civ.compiled(&Slots::default()).unwrap();
    let hp = Catalogue(Some(&initial))
        .building(BuildingKind::Castle)
        .unwrap()
        .hp;
    for (command, active) in [
        ((0, castle, -1, 0, f32::from(hp)), false),
        ((5, castle, -1, 0, 1.004), true),
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands = vec![command];
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(rules.tech_available(tech), active);
        if active {
            assert!(rules.research_effect(tech).contains("+0.4%"));
        }
    }
}

#[test]
fn either_exclusive_promotion_opens_training_for_the_shared_successor() {
    let mut rules = CivilisationRules::new(1);
    rules.exclude_pair(Tech::Crossbowman, Tech::EliteSkirmisher);
    rules.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: Tech::EliteSkirmisher.bit(),
            required: 1,
        },
        upgrade: UnitUpgrade {
            from: UnitKind::Skirmisher,
            to: UnitKind::Crossbowman,
        },
    });
    let target = Catalogue(Some(&rules)).unit(UnitKind::Crossbowman).unwrap();
    let site = target.sites[0];
    assert!(!target.unlocked(site, 0));
    assert!(target.unlocked(site, Tech::Crossbowman.bit()));
    assert!(target.unlocked(site, Tech::EliteSkirmisher.bit()));
}

#[test]
fn public_commands_reach_deployed_weapons_and_fallback_speed_but_skip_unchanged_terms() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    let base = civ.compiled(&Slots::default()).unwrap();
    let archer = base.unit(UnitKind::Archer).unwrap();
    let deployed = UnitKind::TrebuchetUnpacked;
    assert!(base.unit_available(UnitKind::Trebuchet));
    assert!(!base.unit_available(deployed));
    for (command, offered) in [
        ((0, 4, -1, 12, f32::from(archer.range)), false),
        ((4, 42, -1, 12, 1.), true),
        ((5, -1, 4, 5, 1.1), true),
        ((1, 78, 0, -1, 0.3), false),
        ((1, 46, 0, -1, 0.3), false),
        ((1, 78, 0, -1, 0.15), true),
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands = vec![command];
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(rules.tech_available(tech), offered, "{command:?}");
        if offered {
            assert!(!rules.research_effect(tech).is_empty());
        }
    }
}

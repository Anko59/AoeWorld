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
fn public_commands_reach_fractional_fishing_rates() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research.get_mut(&id(Tech::Gillnets)).unwrap().commands = vec![(5, 13, -1, 13, 1.005)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(11)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    world.complete_research(owner, Tech::Gillnets, &mut Vec::new());
    assert_eq!(world.fishing_ship_permyriad(owner), 10050);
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
        assert!(rules.tech_available(tech));
        if active {
            assert!(rules.research_effect(tech).contains("+0.4%"));
        }
    }
}

#[test]
fn either_promotion_opens_training_for_the_shared_successor() {
    let mut rules = CivilisationRules::new(1);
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
    assert!(
        crate::civilisation::Catalogue(Some(&base))
            .unit(deployed)
            .is_none_or(|entry| entry.sites.is_empty())
    );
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
        assert!(rules.tech_available(tech), "{command:?}");
        if offered {
            assert!(!rules.research_effect(tech).is_empty());
        }
    }
}

#[test]
fn public_commands_reach_only_present_jobs_and_describe_fractional_rates() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    civ.tree.retain(|node| node.name != "FishingShip");
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.unit_available(UnitKind::FishingShip));
    assert!(rules.tech_available(tech));
    civ.research.get_mut(&id(tech)).unwrap().commands = vec![
        (5, 13, -1, 13, 1.3),
        (4, 13, -1, 14, 2.),
        (5, 214, -1, 13, 1.005),
        (1, 78, 0, -1, 0.125),
        (1, 46, 0, -1, 0.175),
    ];
    let rules = civ.compiled(&Slots::default()).unwrap();
    let text = rules.research_effect(tech);
    assert!(!text.contains("Fishing ship"));
    assert!(text.contains("Farming: +0.5%"));
    assert!(text.contains("Market commission: 12.5%"));
    assert!(text.contains("Tribute fee: 17.5%"));
    assert_eq!(rules.tribute_cost(tech.bit(), 100), 118);
}

#[test]
fn deployed_weapon_projections_match_the_world_without_a_training_card() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let kind = UnitKind::TrebuchetUnpacked;
    let unit = world.spawn_kind(owner, kind, position(50, 50)).unwrap();
    let before = world.unit_stats(unit).unwrap();
    let tech = Tech::SiegeEngineers;
    world.complete_research(owner, tech, &mut Vec::new());
    let after = world.unit_stats(unit).unwrap();
    assert_eq!(after.range, before.range + 1);
    assert_eq!(crate::researched_stats(kind, false, tech.bit()), after);
    assert_eq!(
        crate::apply_research_stats(before, false, tech.bit()),
        after
    );
}

#[test]
fn an_explicit_tower_age_command_replaces_the_record_delta_before_and_after_construction() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tower = BuildingKind::WatchTower;
    let target = civ
        .tree
        .iter()
        .find(|node| node.name == "WatchTower")
        .unwrap()
        .id as i16;
    civ.research.get_mut(&id(Tech::CastleAge)).unwrap().commands = vec![(5, target, -1, 0, 1.2)];
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .set_civilisation_rules(owner, civ.compiled(&Slots::default()).unwrap())
        .unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    world.complete_research(owner, Tech::FeudalAge, &mut Vec::new());
    let place = |w: &mut GameWorld, x| {
        w.insert_building(
            owner,
            tower,
            aoe_core::TileRect::from_xywh(x, 20, 1, 1),
            true,
        )
        .unwrap()
    };
    let first = place(&mut world, 10);
    let before = world.building(first).unwrap().max_hp;
    world.complete_research(owner, Tech::CastleAge, &mut Vec::new());
    let second = place(&mut world, 15);
    for id in [first, second] {
        assert_eq!(world.building(id).unwrap().max_hp, before * 6 / 5);
    }
}

#[test]
fn reverse_order_building_research_reaches_the_same_terminal_rank_as_construction() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let place = |w: &mut GameWorld, x| {
        w.insert_building(
            owner,
            BuildingKind::WatchTower,
            aoe_core::TileRect::from_xywh(x, 20, 1, 1),
            true,
        )
        .unwrap()
    };
    let first = place(&mut world, 10);
    world.complete_research(owner, Tech::Keep, &mut Vec::new());
    assert_eq!(
        world.building(first).unwrap().kind,
        BuildingKind::WatchTower
    );
    world.complete_research(owner, Tech::GuardTower, &mut Vec::new());
    let second = place(&mut world, 15);
    let old = world.building(first).unwrap();
    let new = world.building(second).unwrap();
    assert_eq!(old.kind, BuildingKind::Keep);
    assert_eq!(
        (old.kind, old.max_hp, old.los),
        (new.kind, new.max_hp, new.los)
    );
}

#[test]
fn public_commands_reach_only_effective_speed_and_explicit_age_changes() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::FeudalAge))
        .unwrap()
        .commands
        .clear();
    let tech = Tech::Gillnets;
    for commands in [
        vec![(5, -1, 4, 5, 1.006)],
        vec![(5, -1, 4, 5, 1.5), (0, 83, -1, 5, 1.)],
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands = commands;
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert!(rules.tech_available(tech));
    }
    let mut rules = civ.compiled(&Slots::default()).unwrap();
    rules.set_gather_carry(GatherSource::FishingShip, 15);
    let menu = crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
    assert_eq!(menu.fishing_capacity(Tech::FishingLines.bit()), 35);
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let place = |w: &mut GameWorld, x| {
        w.insert_building(
            owner,
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(x, 20, 2, 2),
            true,
        )
        .unwrap()
    };
    let first = place(&mut world, 10);
    let before = world.building(first).unwrap().max_hp;
    world.complete_research(owner, Tech::FeudalAge, &mut Vec::new());
    let second = place(&mut world, 15);
    for id in [first, second] {
        assert_eq!(world.building(id).unwrap().max_hp, before);
    }
}

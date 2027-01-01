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
        assert_eq!(rules.tech_available(tech), offered, "{command:?}");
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
    assert!(!rules.tech_available(tech));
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
fn actual_imported_reach_can_change_without_a_displayed_range_change() {
    let mut rules = CivilisationRules::new(1);
    let kind = UnitKind::from_imported_land(0).unwrap();
    let tech = Tech::from_imported_slot(0).unwrap();
    let mut combat = *crate::unit_combat(UnitKind::Archer);
    combat.kind = kind;
    for (change, active) in [
        (NativeStatChange::Set(425), false),
        (NativeStatChange::Add(25), true),
    ] {
        rules.add_imported_unit(ImportedUnit {
            native_id: 3001,
            name: "Marsh bowman".into(),
            age: Age::Feudal,
            combat,
            training_sites: vec![],
            required: None,
            counted_prerequisites: None,
            projectile: None,
            range_hundredths: [0, 425],
            unit_class: 6,
            stat_effects: vec![NativeUnitEffect {
                tech,
                stat: NativeUnitStat::Range,
                change,
            }],
        });
        let unit = rules.imported_unit(kind).unwrap();
        assert_eq!(unit.researched_combat(tech.bit()), combat);
        assert_eq!(unit.reach(tech.bit()), if active { 450 } else { 425 });
        assert_eq!(rules.has_permanent_effect(tech), active);
    }
}

#[test]
fn public_commands_reach_the_actual_accuracy_cap() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    for (command, active) in [
        ((0, 39, -1, 11, 100.), true),
        ((0, 39, -1, 11, 50.), false),
        ((4, 4, -1, 11, 5.), false),
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands = vec![command];
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(rules.tech_available(tech), active, "{command:?}");
    }
}

#[test]
fn public_commands_reach_fishing_ship_fallback_speed_but_require_effective_blast_damage() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    civ.research.get_mut(&id(tech)).unwrap().commands = vec![(5, 13, -1, 5, 1.1)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(tech));
    civ.research.get_mut(&id(tech)).unwrap().commands = vec![(4, 4, -1, 22, 1.)];
    let mut rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.tech_available(tech));
    for (damage_hundredths, attack_level, effective) in
        [(0, 0, false), (100, 3, false), (100, 0, true)]
    {
        rules.set_unit_damage(
            UnitKind::Archer,
            NativeDamage {
                blast: NativeBlast {
                    damage_hundredths,
                    attack_level,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        assert_eq!(rules.has_permanent_effect(tech), effective);
    }
}

#[test]
fn public_commands_reach_only_consumed_secondary_classes_on_compact_units() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    for (attribute, class, offered) in [
        (9, 8, false),
        (8, 8, false),
        (9, 11, true),
        (9, 17, true),
        (9, 27, true),
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands =
            vec![(4, 4, -1, attribute, (class * 256 + 1) as f32)];
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(rules.tech_available(tech), offered, "{attribute}/{class}");
    }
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
fn public_commands_reach_only_sites_with_queues() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    for (name, offered) in [("House", false), ("Barracks", true), ("Blacksmith", true)] {
        let target = civ.tree.iter().find(|node| node.name == name).unwrap().id as i16;
        civ.research.get_mut(&id(tech)).unwrap().commands = vec![(5, target, -1, 13, 1.2)];
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(rules.tech_available(tech), offered, "{name}");
    }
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
fn public_commands_reach_only_whole_tiles_of_tower_range() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    for attr in [12, 20] {
        for amount in [0.25, 1.] {
            civ.research.get_mut(&id(tech)).unwrap().commands = vec![(4, 79, -1, attr, amount)];
            let rules = civ.compiled(&Slots::default()).unwrap();
            assert_eq!(rules.tech_available(tech), amount == 1.);
        }
    }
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
        assert!(!rules.tech_available(tech));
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

#[test]
fn naval_bonus_needs_a_building_weapon() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    for (target, offered) in [(70, false), (79, true)] {
        civ.research.get_mut(&id(tech)).unwrap().commands = vec![(4, target, -1, 9, 4097.)];
        assert_eq!(
            civ.compiled(&Slots::default())
                .unwrap()
                .tech_available(tech),
            offered
        );
    }
}

#[test]
fn a_mandatory_assignment_is_not_sold_twice() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    for command in [(1, 78, 0, -1, 0.15), (0, 4, -1, 0, 85.), (0, 70, -1, 1, 7.)] {
        for tech in [Tech::FishingLines, Tech::Gillnets] {
            civ.research.get_mut(&id(tech)).unwrap().commands = vec![command];
        }
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert!(rules.tech_available(Tech::FishingLines), "{command:?}");
        assert!(!rules.tech_available(Tech::Gillnets), "{command:?}");
    }
}

#[test]
fn capacity_changes_include_hunters_and_profession_bonuses() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let tech = Tech::Gillnets;
    civ.research.get_mut(&id(tech)).unwrap().commands = vec![(5, -1, 4, 14, 0.95)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(tech));
    assert_eq!(rules.carry_capacity(tech.bit(), 10, false), 10);
    assert_eq!(rules.carry_capacity(tech.bit(), 35, false), 34);
    civ.research.get_mut(&id(tech)).unwrap().commands = vec![(5, -1, 4, 14, 0.98)];
    let mut rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.has_permanent_effect(tech));
    rules.set_gather_carry(GatherSource::Hunt, 20);
    assert!(rules.has_permanent_effect(tech));
}

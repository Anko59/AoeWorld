//! A line crosses the fixed-code boundary in a running world.
use super::*;
use aoe_core::TileRect;

#[test]
fn imperial_skirmishers_replace_fielded_queued_and_new_orders_and_keep_their_kills() {
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(11);
    let base = UnitKind::Skirmisher;
    let elite = UnitKind::EliteSkirmisher;
    let imperial = UnitKind::from_imported_land(319).unwrap();
    let upgrade = Tech::from_imported_slot(0).unwrap();
    let site = BuildingKind::ArcheryRange;
    let mut combat = *crate::unit_combat(elite);
    combat.kind = imperial;
    combat.hp = 63;
    let seconds = combat.training.unwrap().seconds;
    rules.add_imported_unit(ImportedUnit {
        native_id: 3001,
        name: "Imperial Skirmisher".into(),
        age: Age::Imperial,
        combat,
        training_sites: vec![TrainingSite {
            building: site,
            seconds,
            required: None,
        }],
        required: Some(upgrade),
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0, 400],
        death_millis: None,
        unit_class: 0,
        stat_effects: vec![],
    });
    rules.add_imported_research(
        upgrade,
        ImportedResearch {
            native_id: 3101,
            name: "Imperial Skirmisher".into(),
            site,
            age: Age::Imperial,
            baseline: ResearchBaseline {
                cost: Stockpile::default(),
                seconds: 10,
                requirement: None,
            },
            upgrades: vec![UnitUpgrade {
                from: elite,
                to: imperial,
            }],
        },
    );
    world.set_civilisation_rules(own, rules.clone()).unwrap();
    world.set_civilisation_rules(enemy, rules).unwrap();
    world
        .initialize_village(own, TileCoord::new(30, 30))
        .unwrap();
    let range = world
        .insert_building(own, site, TileRect::from_xywh(50, 50, 3, 3), true)
        .unwrap();
    let state = world.economy.players.get_mut(&own).unwrap();
    state.population_cap = 40;
    state.age = Age::Imperial;
    state.stockpile.food = 900;
    state.stockpile.wood = 900;
    let soldier = world.spawn_kind(own, base, position(43, 42)).unwrap();
    world.issue_train(own, range, base).unwrap();
    let castle = BuildingKind::Castle;
    let side = castle.rules().side;
    let fort = world
        .insert_building(own, castle, TileRect::from_xywh(60, 60, side, side), true)
        .unwrap();
    let guard = world.spawn_kind(own, base, position(59, 60)).unwrap();
    world.issue_garrison(own, guard, fort).unwrap();
    let mut changed = Vec::new();
    world.advance_garrisons(&mut changed);
    assert_eq!(world.building(fort).unwrap().garrison[0].unit.id, guard);
    world.complete_research(own, Tech::EliteSkirmisher, &mut changed);
    assert_eq!(world.unit(soldier).unwrap().kind, elite);
    assert_eq!(
        world.building(range).unwrap().production_queue[0]
            .kind
            .unit(),
        Some(elite)
    );
    assert_eq!(world.building(fort).unwrap().garrison[0].unit.kind, elite);
    assert_eq!(world.unit_census()[&own][elite as usize], 2);
    world.complete_research(own, upgrade, &mut changed);
    assert_eq!(world.unit(soldier).unwrap().kind, imperial);
    assert_eq!(world.unit(soldier).unwrap().max_hp, combat.hp);
    assert_eq!(world.unit_census()[&own][elite as usize], 0);
    let guard = world.building(fort).unwrap().garrison[0].unit;
    assert_eq!((guard.kind, guard.max_hp), (imperial, combat.hp));
    assert_eq!(world.unit_census()[&own][imperial as usize], 2);
    for order in [base, elite, imperial] {
        world.issue_train(own, range, order).unwrap();
    }
    let queue = &world.building(range).unwrap().production_queue;
    assert_eq!(queue.len(), 4);
    assert!(queue.iter().all(|slot| slot.kind.unit() == Some(imperial)));
    let target = world.spawn_kind(enemy, imperial, position(43, 43)).unwrap();
    world.resolve_hit(
        (soldier, own),
        target,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut changed,
    );
    let records = world.selected_combat_records(own, &[soldier]);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, imperial.actor_key());
    assert_eq!(records[0].kills_by.get(&imperial.actor_key()), Some(&1));
}

#[test]
fn availability_covers_the_last_code_without_masking_a_lower_row() {
    let mut profile = CivilisationRules::new(1);
    let last = *UnitKind::CODES.last().unwrap();
    let low = UnitKind::CODES[last as usize % 64];
    assert!(!profile.unit_available(last));
    assert!(profile.unit_available(low));
    profile.set_unit_available(last, true);
    assert!(profile.unit_available(last));
    assert!(
        !profile.valid(),
        "a seat cannot enable a code without a row"
    );
    profile.set_unit_available(low, false);
    assert!(profile.unit_available(last));
    profile.set_unit_available(last, false);
    assert!(profile.valid());
    assert!(!profile.unit_available(low));
}

#[test]
fn arming_orders_follow_the_actual_weapon_in_both_code_ranges() {
    let own = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(9);
    let unarmed = UnitKind::from_imported_land(315).unwrap();
    let mut combat = *crate::unit_combat(UnitKind::Militia);
    combat.attack = 0;
    rules.set_unit(combat);
    combat.kind = unarmed;
    rules.add_imported_unit(ImportedUnit {
        native_id: 2700,
        name: "Guide".into(),
        combat,
        age: Age::Dark,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0; 2],
        death_millis: None,
        stat_effects: vec![],
        unit_class: 18,
    });
    world.set_civilisation_rules(own, rules).unwrap();
    for (n, kind) in [UnitKind::Militia, unarmed].into_iter().enumerate() {
        let id = world
            .spawn_kind(own, kind, position(34 + n as i32, 34))
            .unwrap();
        assert!(!world.autonomous_kind(own, kind));
        assert!(matches!(
            world.issue_patrol(own, id, position(64, 64)),
            Err(crate::EconomyError::WrongUnitKind)
        ));
    }
    assert!(world.autonomous_kind(own, UnitKind::Archer));
}

#[test]
fn command_codes_never_borrow_a_weapon_or_training_from_another_unit() {
    for kind in UnitKind::CODES {
        let combat = crate::unit_combat(kind);
        assert_eq!(combat.kind, kind);
        if crate::civilisation::Catalogue(None).unit(kind).is_none() {
            assert!(combat.training.is_none());
            assert_eq!(combat.attack, 0);
        }
    }
}

#[test]
fn public_technology_pairs_are_the_only_source_of_rank_edges() {
    let rules = CivilisationRules::new(1);
    let menu = crate::BrowserContent::decode(&crate::browser_content()).unwrap();
    let mut edges = 0;
    for row in &crate::TECH_RULES {
        let crate::TechEffect::UpgradeUnits(pairs) = row.effect else {
            continue;
        };
        for &(from, to) in pairs {
            let research = row.tech.bit();
            assert_eq!(to.required_tech(), Some(row.tech));
            assert_eq!(from.production_line(), to.production_line());
            assert_eq!(rules.upgrade_unit(from, research), to);
            assert_eq!(rules.upgrade_unit(from.production_line(), research), to);
            assert_eq!(menu.current(from, research), to);
            assert_eq!(menu.current(from.production_line(), research), to);
            assert_eq!(menu.line(from), menu.line(to));
            edges += 1;
        }
    }
    assert!(edges > 20);
    assert_eq!(UnitKind::FireShip.production_line(), UnitKind::FireGalley);
    assert_eq!(
        UnitKind::TrebuchetUnpacked.production_line(),
        UnitKind::Trebuchet
    );
}

#[test]
fn replacing_a_dock_arms_the_existing_site_and_keeps_its_queue() {
    use crate::{BuildingAttack, DamageKind};
    let owner = PlayerId(0);
    let dock = BuildingKind::Dock;
    let harbour = BuildingKind::from_imported_slot(0).unwrap();
    let upgrade = Tech::from_imported_slot(0).unwrap();
    let mut profile = CivilisationRules::new(1);
    let attack = BuildingAttack {
        attack: 6,
        kind: DamageKind::Pierce,
        range: 8,
        min_range: 1,
        period_centiseconds: 200,
    };
    profile.add_imported_building(
        harbour,
        ImportedBuilding {
            native_id: 3201,
            name: "Armed harbour".to_owned(),
            age: Age::Castle,
            baseline: BuildingBaseline {
                cost: Stockpile::default(),
                seconds: 35,
                hp: 2345,
                los: 10,
                footprint: [3, 3],
                melee_armour: 0,
                pierce_armour: 7,
                attack: Some(attack),
            },
            required: None,
            population_support: 0,
            garrison: 0,
            accepts: [false; 4],
            shoreline: true,
            projectile: None,
        },
    );
    for (kind, native_id, name) in [(dock, 45, "Dock"), (harbour, 3201, "Armed harbour")] {
        profile.bind_building(
            kind,
            BuildingBinding {
                native_id,
                name: name.to_owned(),
                button: 5,
            },
        );
    }
    profile.add_imported_research(
        upgrade,
        ImportedResearch {
            native_id: 3202,
            name: "Defensive works".to_owned(),
            site: BuildingKind::Castle,
            age: Age::Castle,
            baseline: ResearchBaseline {
                cost: Stockpile::default(),
                seconds: 10,
                requirement: None,
            },
            upgrades: vec![],
        },
    );
    profile.add_building_upgrade(BuildingUpgrade {
        from: dock,
        to: harbour,
        tech: upgrade,
    });
    assert!(
        !Catalogue(Some(&profile))
            .building(harbour)
            .unwrap()
            .buildable
    );
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, profile).unwrap();
    world
        .initialize_village(owner, TileCoord::new(30, 30))
        .unwrap();
    let site = world
        .insert_building(owner, dock, TileRect::from_xywh(50, 50, 3, 3), true)
        .unwrap();
    let state = world.economy.players.get_mut(&owner).unwrap();
    state.stockpile.wood = 500;
    state.population_cap = 40;
    state.age = Age::Castle;
    world
        .issue_train(owner, site, UnitKind::FishingShip)
        .unwrap();
    assert_eq!(world.building_attack(owner, dock), None);
    world.complete_research(owner, upgrade, &mut Vec::new());
    let building = world.building(site).unwrap();
    assert_eq!(building.kind, dock);
    assert_eq!(building.max_hp, 2345);
    assert_eq!(building.los, 10);
    assert_eq!(
        building.production_queue[0].kind.unit(),
        Some(UnitKind::FishingShip)
    );
    assert_eq!(world.building_attack(owner, dock), Some(attack));
    assert_eq!(world.building_arrow_count(site), 1);
    assert!(world.combat.tower_ready.contains_key(&site));
    let second = world
        .insert_building(owner, dock, TileRect::from_xywh(60, 60, 3, 3), true)
        .unwrap();
    assert_eq!(world.building(second).unwrap().max_hp, 2345);
    assert_eq!(world.building_arrow_count(second), 1);
}

#[test]
fn no_building_code_borrows_a_house_or_offers_an_unbound_recipe() {
    let menu = crate::BrowserContent::decode(&crate::browser_content()).unwrap();
    for kind in BuildingKind::CODES {
        let row = kind.rules();
        let card = menu.observed_building(kind, None);
        let combat = crate::building_combat(kind);
        assert_eq!(row.kind, kind);
        assert_eq!(card.kind, kind as u8);
        assert_eq!(combat.kind, kind);
        if kind.identity().is_none() {
            assert!(!card.buildable && !row.buildable);
            assert_eq!(card.population_support, 0);
            assert!(!card.has_training());
            assert!(combat.attack.is_none());
            assert_eq!(row.cost, Stockpile::default());
        }
    }
}

#[test]
fn a_three_site_cycle_never_counts_as_a_building_rank() {
    let mut profile = CivilisationRules::new(1);
    let [a, b, c] = [0, 1, 2].map(|i| BuildingKind::from_imported_slot(i).unwrap());
    for (i, kind) in [a, b, c].into_iter().enumerate() {
        profile.bind_building(
            kind,
            BuildingBinding {
                name: format!("Site {i}"),
                native_id: 3200 + i as u16,
                button: 5,
            },
        );
    }
    for (from, to) in [(a, b), (b, c), (c, a)] {
        assert!(profile.roster.valid());
        profile.add_building_upgrade(BuildingUpgrade {
            from,
            to,
            tech: Tech::CastleAge,
        });
    }
    assert!(!profile.roster.valid());
}

use super::*;
use aoe_core::TileRect;

#[test]
fn shipwright_applies_the_native_wood_discount_once() {
    use crate::civilisation::{
        NativePriceEffect, NativeStatChange, PriceTarget, unit_production_price,
    };
    let kind = UnitKind::FishingShip;
    let base = Stockpile {
        wood: 75,
        ..Default::default()
    };
    let mut profile = CivilisationRules::new(1);
    profile.set_price_effects(
        PriceTarget::Unit(kind),
        vec![NativePriceEffect {
            tech: Tech::Shipwright,
            resource: Some(aoe_core::ResourceKind::Wood),
            change: NativeStatChange::Multiply(8_000),
        }],
    );
    let researched = Tech::Shipwright.bit();
    assert_eq!(
        unit_production_price(Some(profile.prices()), kind, researched, base).wood,
        60
    );
    assert_eq!(unit_production_price(None, kind, researched, base).wood, 60);
}

#[test]
fn castle_unit_census_counts_the_distinct_alternate_site_actor_after_restore() {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let player = PlayerId(0);
    let mut world = GameWorld::new(config).unwrap();
    let mut rules = CivilisationRules::new(7);
    for (slot, site, name, age) in [
        (0, BuildingKind::Castle, "Bog hunter", Age::Castle),
        (1, BuildingKind::Barracks, "Bog hunter", Age::Castle),
        (2, BuildingKind::Barracks, "Ordinary guard", Age::Castle),
        (3, BuildingKind::Barracks, "Bog hunter", Age::Feudal),
    ] {
        let kind = UnitKind::from_imported_land(slot).unwrap();
        let mut combat = *crate::unit_combat(UnitKind::Archer);
        combat.kind = kind;
        rules.add_imported_unit(ImportedUnit {
            native_id: 3001 + slot as u16,
            name: name.into(),
            age,
            combat,
            training_sites: vec![TrainingSite {
                building: site,
                seconds: 22,
                required: None,
            }],
            required: None,
            counted_prerequisites: None,
            projectile: None,
            windup_millis: None,
            range_hundredths: [0, 400],
            death_millis: None,
            unit_class: 6,
            stat_effects: vec![],
        });
    }
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    for slot in 0..4 {
        world
            .spawn_kind(
                player,
                UnitKind::from_imported_land(slot).unwrap(),
                position(42 + slot as i32, 42),
            )
            .unwrap();
    }
    assert_eq!(world.state_census().castle_unique_units, 2);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.state_census().castle_unique_units, 2);
}

#[test]
fn imported_unit_uses_each_training_sites_time_and_elite_research() {
    let base = UnitKind::from_imported_land(0).unwrap();
    let elite = UnitKind::from_imported_land(1).unwrap();
    let upgrade = Tech::from_imported_slot(0).unwrap();
    let player = PlayerId(0);
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let mut profile = CivilisationRules::new(7);
    let mut combat = *crate::unit_combat(UnitKind::Archer);
    combat.kind = base;
    combat.hp = 52;
    combat.training = Some(crate::UnitTraining {
        cost: crate::UnitCost {
            wood: 17,
            gold: 13,
            ..Default::default()
        },
        seconds: 2,
    });
    let imported = ImportedUnit {
        native_id: 3001,
        name: "Bog hunter".into(),
        age: Age::Castle,
        combat,
        training_sites: vec![
            TrainingSite {
                building: BuildingKind::Castle,
                seconds: 2,
                required: None,
            },
            TrainingSite {
                building: BuildingKind::ArcheryRange,
                seconds: 4,
                required: None,
            },
        ],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0, 400],
        death_millis: None,
        unit_class: 6,
        stat_effects: vec![],
    };
    profile.add_imported_unit(imported.clone());
    profile.add_imported_unit(ImportedUnit {
        native_id: 3002,
        name: "Elite bog hunter".into(),
        age: Age::Imperial,
        required: Some(upgrade),
        combat: crate::UnitCombat {
            kind: elite,
            hp: 70,
            ..combat
        },
        ..imported
    });
    profile.add_imported_research(
        upgrade,
        ImportedResearch {
            native_id: 3020,
            name: "Elite bog hunter".into(),
            site: BuildingKind::Castle,
            age: Age::Imperial,
            baseline: ResearchBaseline {
                cost: Stockpile {
                    gold: 5,
                    ..Default::default()
                },
                seconds: 1,
                requirement: None,
            },
            upgrades: vec![UnitUpgrade {
                from: base,
                to: elite,
            }],
        },
    );
    world.set_civilisation_rules(player, profile).unwrap();
    let browser = world.native_browser_content(player).unwrap().encode();
    let browser = NativeBrowserContent::decode(&browser).unwrap();
    let seat = browser.owner().unwrap();
    assert_eq!(seat.unit(base).unwrap().combat, combat);
    assert_eq!(seat.unit(elite).unwrap().required, Some(upgrade));
    assert_eq!(seat.research[0].0, upgrade);
    let replacement = seat
        .replacements
        .iter()
        .find(|r| r.upgrade.from == base)
        .unwrap();
    assert_eq!(replacement.upgrade.to, elite);
    assert!(!replacement.requirement.met(0));
    assert!(replacement.requirement.met(upgrade.bit()));
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let castle = world
        .insert_building(
            player,
            BuildingKind::Castle,
            TileRect::from_xywh(40, 40, 4, 4),
            true,
        )
        .unwrap();
    let range = world
        .insert_building(
            player,
            BuildingKind::ArcheryRange,
            TileRect::from_xywh(50, 50, 3, 3),
            true,
        )
        .unwrap();
    let state = world.economy.players.get_mut(&player).unwrap();
    state.population_cap = 30;
    state.stockpile.wood = 100;
    state.stockpile.gold = 100;
    state.age = Age::Castle;
    assert_eq!(
        world.issue_train(player, castle, elite),
        Err(EconomyError::RequiresImperialAge)
    );
    world.issue_train(player, castle, base).unwrap();
    world.issue_train(player, range, base).unwrap();
    for (building, seconds) in [(castle, 2), (range, 4)] {
        let queued = world.building(building).unwrap().production_queue[0];
        assert_eq!(queued.total_ticks, seconds * u64::from(config.tick_hz));
        assert_eq!(queued.paid.gold, 13);
    }
    for _ in 0..(4 * config.tick_hz + 2) {
        world.advance();
    }
    assert_eq!(
        world
            .units()
            .filter(|u| u.kind == base && u.max_hp == 52)
            .count(),
        2
    );
    assert_eq!(world.state_census().castle_unique_units, 2);
    world.economy.players.get_mut(&player).unwrap().age = Age::Imperial;
    world.issue_research(player, castle, upgrade).unwrap();
    world.issue_train(player, range, base).unwrap();
    for _ in 0..(6 * config.tick_hz) {
        world.advance();
    }
    assert!(world.has_researched(player, upgrade));
    assert_eq!(
        world
            .units()
            .filter(|u| u.kind == elite && u.max_hp == 70)
            .count(),
        3
    );
    assert_eq!(world.state_census().castle_unique_units, 3);
    assert!(!world.units().any(|u| u.kind == base));
}

#[test]
fn imported_building_respects_native_placement_cost_housing_and_age() {
    let config = WorldConfig::new(100, 100, Seed(91)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    let player = PlayerId(0);
    let kind = BuildingKind::from_imported_slot(0).unwrap();
    let mut rules = CivilisationRules::new(3);
    rules.add_imported_building(
        kind,
        ImportedBuilding {
            native_id: 3000,
            name: "Storehouse".into(),
            age: Age::Feudal,
            baseline: BuildingBaseline {
                cost: Stockpile {
                    wood: 42,
                    ..Default::default()
                },
                seconds: 15,
                hp: 610,
                los: 3,
                footprint: [2, 3],
                melee_armour: 0,
                pierce_armour: 7,
                attack: None,
            },
            required: None,
            population_support: 4,
            garrison: 5,
            accepts: [false, true, false, false],
            shoreline: false,
            projectile: None,
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    let browser = world.native_browser_content(player).unwrap().encode();
    let browser = NativeBrowserContent::decode(&browser).unwrap();
    let imported = browser.owner().unwrap().building(kind).unwrap();
    assert_eq!(imported.footprint, [2, 3]);
    assert_eq!(imported.population_support, 4);
    assert_eq!(imported.cost.wood, 42);
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let initial = world.player_economy(player).unwrap();
    let origin = TileCoord::new(44, 40);
    assert_eq!(
        world.issue_build(player, &[], kind, origin, false),
        Err(EconomyError::RequiresFeudalAge)
    );
    world.economy.players.get_mut(&player).unwrap().age = Age::Feudal;
    let id = world.issue_build(player, &[], kind, origin, false).unwrap();
    let building = world.building(id).unwrap();
    assert_eq!(
        building.footprint,
        TileRect::from_xywh(origin.x, origin.y, 2, 3)
    );
    assert_eq!(building.max_hp, 610);
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.wood,
        initial.stockpile.wood - 42
    );
    world.issue_cancel_construction(player, id).unwrap();
    let id = world
        .insert_building(
            player,
            kind,
            TileRect::from_xywh(origin.x, origin.y, 2, 3),
            true,
        )
        .unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().population_cap,
        initial.population_cap + 4
    );
    assert_eq!(
        world.nearest_dropoff(player, origin, aoe_map::ResourceKind::Wood),
        Some(id)
    );
}

#[test]
fn the_seat_starts_with_its_native_scout_and_uses_automatic_upgrades() {
    let player = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(81)).unwrap()).unwrap();
    let scout = UnitKind::from_imported_land(0).unwrap();
    let successor = UnitKind::from_imported_land(1).unwrap();
    let mut profile = CivilisationRules::new(6);
    for (kind, id) in [(scout, 501), (successor, 502)] {
        profile.add_imported_unit(ImportedUnit {
            native_id: id,
            name: format!("Scout {id}"),
            age: Age::Dark,
            combat: UnitCombat {
                kind,
                ..*crate::unit_combat(UnitKind::Scout)
            },
            training_sites: vec![],
            required: None,
            counted_prerequisites: None,
            projectile: None,
            windup_millis: None,
            range_hundredths: [0, 0],
            death_millis: None,
            unit_class: 6,
            stat_effects: vec![],
        });
    }
    profile.set_starting_scout(scout);
    profile.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: Tech::FeudalAge.bit() | Tech::CastleAge.bit(),
            required: 2,
        },
        upgrade: UnitUpgrade {
            from: scout,
            to: successor,
        },
    });
    world.set_civilisation_rules(player, profile).unwrap();
    let primary = world
        .initialize_village(player, TileCoord::new(35, 35))
        .unwrap();
    assert_eq!(world.unit(primary).unwrap().kind, scout);
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    assert_eq!(world.unit(primary).unwrap().kind, scout);
    world.complete_research(player, Tech::CastleAge, &mut Vec::new());
    assert_eq!(world.unit(primary).unwrap().kind, successor);
}

#[test]
fn a_general_recruits_a_seat_specific_archer_at_the_castle() {
    let player = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(6)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(7);
    let kind = UnitKind::from_imported_land(319).unwrap();
    let mut combat = *crate::unit_combat(UnitKind::Archer);
    combat.kind = kind;
    rules.add_imported_unit(ImportedUnit {
        combat,
        native_id: 3200,
        name: "Guard archer".into(),
        age: Age::Castle,
        training_sites: vec![TrainingSite {
            building: BuildingKind::Castle,
            seconds: combat.training.unwrap().seconds,
            required: None,
        }],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        windup_millis: None,
        range_hundredths: [0, 400],
        death_millis: None,
        unit_class: 0,
        stat_effects: vec![],
    });
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let castle = world
        .insert_building(
            player,
            BuildingKind::Castle,
            TileRect::from_xywh(40, 40, 4, 4),
            true,
        )
        .unwrap();
    let state = world.economy.players.get_mut(&player).unwrap();
    state.population_cap = 30;
    state.stockpile.wood = 500;
    state.stockpile.gold = 500;
    state.age = Age::Castle;
    let general = world
        .spawn_kind(player, UnitKind::General, position(45, 45))
        .unwrap();
    world
        .issue_general_mix(player, general, [0, 100, 0, 0, 0])
        .unwrap();
    world.issue_general_training(player, general, true).unwrap();
    for _ in 0..60 {
        world.advance();
    }
    assert_eq!(
        world.building(castle).unwrap().production_queue[0]
            .kind
            .unit(),
        Some(kind)
    );
    assert_eq!(world.unit_class(player, kind), aoe_core::UnitClass::Ranged);
    assert_eq!(world.general_status(general).unwrap().queued, 1);
}

#[test]
fn an_upgrade_can_continue_past_a_shared_rank() {
    let mut profile = CivilisationRules::new(1);
    let imperial = UnitKind::from_imported_land(318).unwrap();
    let tech = Tech::from_imported_slot(0).unwrap();
    profile.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: tech.bit(),
            required: 1,
        },
        upgrade: UnitUpgrade {
            from: UnitKind::EliteSkirmisher,
            to: imperial,
        },
    });
    let known = Tech::EliteSkirmisher.bit() | tech.bit();
    assert_eq!(profile.upgrade_unit(UnitKind::Skirmisher, known), imperial);
}

#[test]
fn matching_elite_actors_join_both_production_lines_across_ages() {
    let [castle, donjon, elite, companion, unrelated] =
        [0, 1, 2, 3, 4].map(|i| UnitKind::from_imported_land(i).unwrap());
    let steps = [(castle, elite), (donjon, companion)].map(|(from, to)| TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: Tech::ImperialAge.bit(),
            required: 1,
        },
        upgrade: UnitUpgrade { from, to },
    });
    // The base actors start in different ages. Only the elite pair matches.
    let lines = line_roots(
        steps,
        [(castle, castle), (elite, elite), (companion, elite)],
    );
    for kind in [castle, donjon, elite, companion] {
        assert_eq!(lines[kind as usize], castle);
    }
    assert_eq!(lines[unrelated as usize], unrelated);
}

use super::*;
use aoe_core::TileRect;

#[test]
fn imported_unit_uses_each_training_sites_time_and_elite_research() {
    let base = UnitKind::from_imported_land(0).unwrap();
    let elite = UnitKind::from_imported_land(1).unwrap();
    let upgrade = Tech::from_imported_slot(1).unwrap();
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
        range_hundredths: [0, 400],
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
    assert!(
        seat.research
            .iter()
            .any(|(tech, row)| *tech == upgrade && row.native_id == 3020)
    );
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

fn native_scout_start() -> (GameWorld, aoe_core::EntityId, UnitKind, UnitKind) {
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
            range_hundredths: [0, 0],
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
    (world, primary, scout, successor)
}

#[test]
fn tournament_native_infantry_scout_can_explore() {
    let (mut world, primary, scout, _) = native_scout_start();
    assert_eq!(world.unit(primary).unwrap().kind, scout);
    world.issue_auto_scout(PlayerId(0), primary, true).unwrap();
    assert!(world.unit(primary).unwrap().auto_scout);
}

#[test]
fn the_seat_starts_with_its_native_scout_and_uses_automatic_upgrades() {
    let player = PlayerId(0);
    let (mut world, primary, scout, successor) = native_scout_start();
    assert_eq!(world.unit(primary).unwrap().kind, scout);
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    assert_eq!(world.unit(primary).unwrap().kind, scout);
    world.complete_research(player, Tech::CastleAge, &mut Vec::new());
    assert_eq!(world.unit(primary).unwrap().kind, successor);
}

#[test]
fn a_captain_recruits_a_seat_specific_archer_at_the_castle() {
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
        range_hundredths: [0, 400],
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
    let captain = world
        .spawn_kind(player, UnitKind::Captain, position(45, 45))
        .unwrap();
    world
        .issue_captain_mix(player, captain, [0, 100, 0, 0, 0])
        .unwrap();
    world.issue_captain_training(player, captain, true).unwrap();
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
    assert_eq!(world.captain_status(captain).unwrap().queued, 1);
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

#[test]
fn a_named_seat_with_only_officer_bindings_keeps_catalogue_upgrades() {
    let mut profile = CivilisationRules::new(7);
    profile.set_name(aoe_core::CIV_TITLES[0].0.into());
    assert_eq!(
        profile.upgrade_unit(UnitKind::Militia, Tech::ManAtArms.bit()),
        UnitKind::ManAtArms
    );
    assert!(
        profile
            .upgrade_line(UnitKind::Militia)
            .contains(&UnitKind::ManAtArms)
    );
}

#[test]
fn supplied_lines_replace_default_ranks_even_when_empty() {
    use UnitKind::{Archer, Crossbowman};
    let profile = CivilisationRules::new(7);
    let usual = Tech::Crossbowman.bit();
    assert_eq!(profile.upgrade_unit(Archer, usual), Crossbowman);
    let mut profile = CivilisationRules::empty(7);
    profile.bind_unit(
        Archer,
        UnitBinding {
            name: "Bow".into(),
            native_id: 9001,
            class: 0,
            age: Age::Feudal,
            counted: None,
            required: None,
            sites: vec![],
            buttons: vec![],
        },
    );
    assert_eq!(profile.upgrade_unit(Archer, usual), Archer);
    assert_eq!(profile.upgrade_line(Archer), vec![Archer]);
    let mut world = GameWorld::new(Default::default()).unwrap();
    world
        .set_civilisation_rules(PlayerId(0), profile.clone())
        .unwrap();
    let encoded = world.native_browser_content(PlayerId(0)).unwrap().encode();
    let browser = NativeBrowserContent::decode(&encoded).unwrap();
    assert!(browser.owner().unwrap().replacements.is_empty());

    let alternative = Tech::Loom.bit();
    profile.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: alternative,
            required: 1,
        },
        upgrade: UnitUpgrade {
            from: Archer,
            to: Crossbowman,
        },
    });
    assert_eq!(profile.upgrade_unit(Archer, usual), Archer);
    assert_eq!(profile.upgrade_unit(Archer, alternative), Crossbowman);
    assert_eq!(profile.upgrade_line(Crossbowman), vec![Archer, Crossbowman]);
}

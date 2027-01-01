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
        range_hundredths: [0, 400],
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
    let port = BuildingKind::from_imported_slot(1).unwrap();
    let mut last = profile.imported_building(harbour).unwrap().clone();
    last.native_id = 3203;
    last.name = "Fortified harbour".into();
    last.baseline.hp = 3000;
    last.baseline.los = 12;
    profile.add_imported_building(port, last);
    profile.bind_building(
        port,
        BuildingBinding {
            native_id: 3203,
            name: "Fortified harbour".into(),
            button: 5,
        },
    );
    profile.add_building_upgrade(BuildingUpgrade {
        from: harbour,
        to: port,
        tech: Tech::Shipwright,
    });
    profile.set_building_durability(
        harbour,
        vec![
            NativeUnitEffect {
                tech: Tech::Masonry,
                stat: NativeUnitStat::HitPoints,
                change: NativeStatChange::Add(1000),
            },
            NativeUnitEffect {
                tech: Tech::Architecture,
                stat: NativeUnitStat::HitPoints,
                change: NativeStatChange::Add(2000),
            },
        ],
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
    world.complete_research(owner, Tech::Masonry, &mut Vec::new());
    world.complete_research(owner, upgrade, &mut Vec::new());
    let building = world.building(site).unwrap();
    assert_eq!(building.kind, dock);
    assert_eq!(building.max_hp, 2355);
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
    assert_eq!(world.building(second).unwrap().max_hp, 2355);
    world.complete_research(owner, Tech::Architecture, &mut Vec::new());
    assert_eq!(world.building(site).unwrap().max_hp, 2375);
    assert_eq!(world.building(second).unwrap().max_hp, 2375);
    assert_eq!(world.building_arrow_count(second), 1);
    let edge = TileCoord::new(40, 51);
    assert_ne!(
        world.visibility(owner, edge),
        crate::TileVisibility::Visible
    );
    world.complete_research(owner, Tech::Shipwright, &mut Vec::new());
    assert_eq!(
        world.visibility(owner, edge),
        crate::TileVisibility::Visible
    );
    let third = world
        .insert_building(owner, dock, TileRect::from_xywh(70, 60, 3, 3), true)
        .unwrap();
    assert_eq!(
        world.visibility(owner, TileCoord::new(82, 61)),
        crate::TileVisibility::Visible
    );
    for id in [site, second, third] {
        let building = world.building(id).unwrap();
        assert_eq!(
            (building.kind, building.max_hp, building.los),
            (dock, 3000, 12)
        );
    }
}

#[test]
fn public_commands_reach_only_eligible_targets_after_final_assignments() {
    use crate::civilisations::{CivilisationPack, bindings, imported::Slots};
    let mut pack: CivilisationPack =
        serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap();
    let civ = &mut pack.civilisations[0];
    let id = |tech| bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1;
    let native = |name: &str| civ.tree.iter().find(|node| node.name == name).unwrap().id as i16;
    for (tech, commands) in [
        (
            Tech::Ballistics,
            vec![
                (0, native("Archer"), -1, 19, 1.),
                (0, native("Archer"), -1, 19, 0.),
                (0, native("Mangonel"), -1, 19, 1.),
                (0, native("FireShip"), -1, 19, 1.),
            ],
        ),
        (Tech::HerbalMedicine, vec![(5, native("Farm"), -1, 108, 3.)]),
        (
            Tech::Atonement,
            vec![(1, 27, 0, -1, 1.), (1, 27, 0, -1, 0.)],
        ),
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands = commands;
    }
    let rules = civ.compiled(&Slots::default()).unwrap();
    for tech in [Tech::Ballistics, Tech::HerbalMedicine, Tech::Atonement] {
        assert!(!rules.tech_available(tech), "{tech:?}");
    }
    civ.research
        .get_mut(&id(Tech::Wheelbarrow))
        .unwrap()
        .commands = vec![(5, -1, 4, 14, 0.)];
    assert!(civ.compiled(&Slots::default()).is_err());
}

#[test]
fn public_commands_reach_only_explicit_successors_and_net_bonuses() {
    use crate::civilisations::{CivilisationPack, bindings, imported::Slots};
    let mut pack: CivilisationPack =
        serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap();
    let civ = &mut pack.civilisations[0];
    let id = |tech| bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1;
    let tech = Tech::Crossbowman;
    let successor = civ
        .tree
        .iter_mut()
        .find(|node| {
            node.name == "Crossbowman" && node.kind == crate::civilisations::TreeKind::Unit
        })
        .unwrap();
    successor.link = Some(4);
    successor.link_kind = Some("Unit".into());
    successor.trigger_tech = Some(id(tech));
    civ.research.get_mut(&id(Tech::Gillnets)).unwrap().commands = vec![
        (4, 13, -1, 14, 5.),
        (4, 13, -1, 14, -5.),
        (4, 214, -1, 14, 5.),
        (4, 214, -1, 14, -5.),
        (1, 69, 1, -1, 5.),
        (1, 69, 1, -1, -5.),
    ];
    for (commands, expected) in [
        (vec![], UnitKind::Archer),
        (vec![(3, 4, 7, -1, 0.)], UnitKind::Skirmisher),
    ] {
        civ.research.get_mut(&id(tech)).unwrap().commands = commands;
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert_eq!(rules.upgrade_unit(UnitKind::Archer, tech.bit()), expected);
        let target = Catalogue(Some(&rules)).unit(UnitKind::Skirmisher).unwrap();
        assert!(target.unlocked(target.sites[0], 0));
        assert!(!rules.tech_available(Tech::Gillnets));
        assert_eq!(rules.outcomes(Tech::Gillnets.bit()).count(), 0);
    }
}

#[test]
fn public_commands_reach_either_exclusive_building_across_restore() {
    let owner = PlayerId(0);
    let source = BuildingKind::Dock;
    let choices = [
        (Tech::Loom, BuildingKind::Mill),
        (Tech::TownWatch, BuildingKind::Market),
    ];
    let mut rules = CivilisationRules::new(42);
    rules.exclude_pair(Tech::Loom, Tech::TownWatch);
    for (tech, to) in choices {
        rules.add_building_upgrade(BuildingUpgrade {
            from: source,
            to,
            tech,
        });
    }
    for (tech, expected) in choices {
        let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
        world.set_civilisation_rules(owner, rules.clone()).unwrap();
        world
            .initialize_village(owner, TileCoord::new(32, 32))
            .unwrap();
        world.complete_research(owner, tech, &mut Vec::new());
        let save = world.snapshot([0; 32]).unwrap();
        let mut restored = GameWorld::new(world.config()).unwrap();
        restored
            .restore_snapshot(&save, [0; 32], &|| false)
            .unwrap();
        assert_eq!(restored.site_actor(owner, source), expected);
    }
}

#[test]
fn public_commands_reach_the_available_site_and_a_trigger_only_building() {
    use crate::civilisations::{CivilisationPack, TreeKind, imported::Slots};
    let mut pack: CivilisationPack =
        serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap();
    let civ = &mut pack.civilisations[0];
    civ.tree.retain(|node| {
        !matches!(
            (node.kind, node.id),
            (TreeKind::Tech, 140) | (TreeKind::Building, 82)
        )
    });
    let tower = civ
        .tree
        .iter_mut()
        .find(|node| node.kind == TreeKind::Building && node.id == 234)
        .unwrap();
    tower.trigger_tech = Some(140);
    tower.age = Some(3);
    let row = civ.research.get_mut(&140).unwrap();
    let mut first = row.locations[0].clone();
    first.building = 82;
    first.seconds = 999;
    row.locations.insert(0, first);
    let rules = civ.compiled(&Slots::default()).unwrap();
    let card = Catalogue(Some(&rules))
        .technology(Tech::GuardTower)
        .unwrap();
    assert_eq!(card.building, BuildingKind::University);
    assert_ne!(card.seconds, 999);
    assert!(rules.tech_available(Tech::GuardTower));
    civ.research.get_mut(&140).unwrap().locations.truncate(1);
    let absent = civ.compiled(&Slots::default()).unwrap();
    assert!(!absent.tech_available(Tech::GuardTower));
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let site = world
        .insert_building(
            owner,
            BuildingKind::WatchTower,
            TileRect::from_xywh(50, 50, 2, 2),
            true,
        )
        .unwrap();
    world.complete_research(owner, Tech::GuardTower, &mut Vec::new());
    assert_eq!(world.building(site).unwrap().kind, BuildingKind::GuardTower);
}

#[test]
fn a_missing_tower_cannot_be_a_paid_successor() {
    use crate::civilisations::{CivilisationPack, imported::Slots};
    let mut pack: CivilisationPack =
        serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap();
    let civ = &mut pack.civilisations[0];
    civ.tree.retain(|node| {
        node.name != "GuardTower" || node.kind != crate::civilisations::TreeKind::Building
    });
    civ.research.get_mut(&65).unwrap().commands = vec![(3, 79, 234, -1, 0.)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.tech_available(Tech::Gillnets));
    assert_eq!(
        rules.current_building(BuildingKind::WatchTower, u128::MAX),
        BuildingKind::WatchTower
    );
}

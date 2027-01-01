use aoe_sdk::{Age, BuildingKind as B, Tech, UnitKind as U};
use aoe_simulation::{
    Age as SimAge, BuildingKind as SimBuilding, Stockpile, Tech as SimTech, UnitKind as SimUnit,
    UnitTraining,
    civilisation::{
        CivilisationRules, ImportedResearch, ImportedUnit, NativeStatChange, NativeUnitEffect,
        NativeUnitStat, ResearchBaseline, ResearchPrerequisites, TrainingSite,
    },
};

use super::{eco, play_fresh, researches, trains, with_age};
use crate::tests::fake::{FakeWorld, Recorder, base, building, unit_of};
use crate::view::Unit;

fn town(age: Age, researched: &[Tech], sites: &[B]) -> FakeWorld {
    let (units, mut buildings) = base(20);
    buildings.extend(
        sites
            .iter()
            .enumerate()
            .map(|(i, &kind)| building(600 + i as u32, kind, (60 + 6 * i as i32, 54))),
    );
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(with_age(eco(800, 700, 600, 20, 200), age, researched));
    world
}

fn set_civ(world: &mut FakeWorld, rules: &CivilisationRules) {
    world.civilisation = Some(aoe_sdk::rules::Civilisation::from_rules(rules.clone()));
}

fn castle_bowman(cost: aoe_simulation::UnitCost, required: Option<SimTech>) -> ImportedUnit {
    let mut combat = *aoe_simulation::unit_combat(SimUnit::Archer);
    combat.kind = SimUnit::ImportedLand000;
    combat.training = Some(UnitTraining { cost, seconds: 17 });
    ImportedUnit {
        native_id: 999,
        name: "Castle Bowman".into(),
        age: SimAge::Castle,
        combat,
        training_sites: vec![TrainingSite {
            building: SimBuilding::Castle,
            seconds: 17,
            required,
        }],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        range_hundredths: [0, 400],
        unit_class: 6,
        stat_effects: vec![],
    }
}

fn recruits(world: &FakeWorld) -> Vec<(u32, U)> {
    let mut board = crate::blackboard::Blackboard::default();
    let config = crate::config::Config::default();
    let mut seat = Recorder::default();
    let mut ctx = crate::context::Context::new(world, &[], &mut board, &config, &mut seat);
    crate::play::military::train(&mut ctx).unwrap();
    trains(&seat)
}

/// The kinds come mixed and again and again: each unit is sorted by its own.
#[test]
fn scouts_army_and_fleet_are_what_the_rules_say_of_every_single_unit() {
    let kinds = [
        U::Spy,
        U::Villager,
        U::Knight,
        U::Scout,
        U::Galley,
        U::FishingShip,
        U::Monk,
        U::Spearman,
        U::Scout,
        U::Captain,
        U::Steward,
    ];
    let mut world = town(Age::Castle, &[Tech::Loom], &[]);
    world.units = (0..60)
        .map(|i| unit_of(200 + i, kinds[i as usize * 7 % kinds.len()], (60, 60)))
        .collect();
    let first = world.units.iter().find(|u| u.kind == U::Scout);
    let first = first.map(|u| u.id);
    for native in [false, true] {
        if native {
            set_civ(&mut world, &CivilisationRules::new(1));
        }
        let mut board = crate::blackboard::Blackboard::default();
        let config = crate::config::Config::default();
        crate::tests::fake::with_context(&world, &[], &mut board, &config, |ctx| {
            let holds = |list: &[Unit], id: u32| list.iter().any(|u| u.id == id);
            for unit in &world.units {
                // Without rules every Scout scouts, with them only the first.
                let scout = unit.kind == U::Scout && (!native || Some(unit.id) == first);
                let soldier = !scout && ctx.land_soldier(unit.kind);
                let warship = !scout && ctx.warship(unit.kind);
                assert_eq!(holds(&ctx.scouts, unit.id), scout, "{native} {unit:?}");
                assert_eq!(holds(&ctx.army, unit.id), soldier, "{native} {unit:?}");
                assert_eq!(holds(&ctx.fleet, unit.id), warship, "{native} {unit:?}");
            }
            for list in [&ctx.scouts, &ctx.army, &ctx.fleet] {
                assert!(!list.is_empty() && list.is_sorted_by_key(|u| u.id));
            }
        });
    }
}

#[test]
fn spends_the_native_price_to_train_a_castle_unit_after_its_prerequisite() {
    let mut world = town(Age::Castle, &[Tech::Loom], &[B::Castle]);
    let mut rules = CivilisationRules::new(1);
    let kind = U::ImportedLand000;
    rules.add_imported_unit(castle_bowman(
        aoe_simulation::UnitCost {
            wood: 400,
            ..Default::default()
        },
        Some(SimTech::Fletching),
    ));
    set_civ(&mut world, &rules);
    assert!(!recruits(&world).contains(&(600, kind)));
    let economy = world.economy.as_mut().unwrap();
    economy.researched.push(Tech::Fletching);
    economy.wood = 399;
    assert!(!recruits(&world).contains(&(600, kind)));
    world.economy.as_mut().unwrap().wood = 400;
    assert!(recruits(&world).contains(&(600, kind)));
}

#[test]
fn researches_the_unique_recruitment_technology_when_its_alternate_site_stands() {
    let mut world = town(Age::Castle, &[Tech::Loom], &[B::Castle]);
    let economy = world.economy.as_mut().unwrap();
    economy.food = 10_000;
    economy.gold = 10_000;
    world.units.push(unit_of(900, U::ImportedLand000, (58, 60)));
    let mut rules = CivilisationRules::new(1);
    let (mut castle, barracks) = castle_bowmen();
    castle.stat_effects.push(NativeUnitEffect {
        tech: SimTech::Imported001,
        stat: NativeUnitStat::HitPoints,
        change: NativeStatChange::Multiply(11_000),
    });
    rules.add_imported_unit(castle);
    rules.add_imported_unit(barracks);
    for (tech, native_id, name) in [
        (SimTech::Imported000, 998, "Barracks recruitment"),
        (SimTech::Imported001, 997, "Protective armour"),
    ] {
        rules.add_imported_research(
            tech,
            ImportedResearch {
                native_id,
                name: name.into(),
                site: SimBuilding::Castle,
                age: SimAge::Castle,
                baseline: ResearchBaseline {
                    cost: Stockpile {
                        gold: 80,
                        ..Default::default()
                    },
                    seconds: 33,
                    requirement: None,
                },
                upgrades: vec![],
            },
        );
    }
    set_civ(&mut world, &rules);
    assert_eq!(
        researches(&play_fresh(&world).1),
        [(600, Tech::Imported001)]
    );

    world.buildings.push(building(601, B::Barracks, (66, 54)));
    assert_eq!(
        researches(&play_fresh(&world).1),
        [(600, Tech::Imported000)]
    );
}

fn castle_bowmen() -> (ImportedUnit, ImportedUnit) {
    let cost = aoe_simulation::UnitCost {
        food: 55,
        ..Default::default()
    };
    let castle = castle_bowman(cost, None);
    let mut barracks = castle.clone();
    barracks.native_id += 1;
    barracks.combat.kind = SimUnit::ImportedLand001;
    barracks.training_sites = vec![TrainingSite {
        building: SimBuilding::Barracks,
        seconds: 22,
        required: Some(SimTech::Imported000),
    }];
    (castle, barracks)
}

#[test]
fn research_budget_sees_the_diffusion_discount_the_server_reports() {
    let mut world = town(Age::Castle, &[Tech::FeudalAge, Tech::CastleAge], &[]);
    world.economy.as_mut().unwrap().research_discounts = vec![aoe_sdk::ResearchDiscount {
        tech: Tech::Loom,
        percent: 30,
    }];
    let mut board = crate::blackboard::Blackboard::default();
    let config = crate::config::Config::default();
    let mut seat = Recorder::default();
    let ctx = crate::context::Context::new(&world, &[], &mut board, &config, &mut seat);
    // Loom costs 50 gold at full price; 30% off is 35.
    assert_eq!(ctx.research_price(Tech::Loom)[2], 35);
}

#[test]
fn researches_a_unique_technology_and_skips_an_unavailable_one() {
    let mut world = town(Age::Castle, &[Tech::Loom], &[B::Castle, B::Blacksmith]);
    let economy = world.economy.as_mut().unwrap();
    economy.food = 10_000;
    economy.gold = 10_000;
    let mut rules = CivilisationRules::new(1);
    rules.set_tech_available(SimTech::Fletching, false);
    rules.set_stock_unit_effects(
        SimUnit::Archer,
        vec![NativeUnitEffect {
            tech: SimTech::Imported000,
            stat: NativeUnitStat::HitPoints,
            change: NativeStatChange::Add(1000),
        }],
    );
    rules.add_imported_research(
        SimTech::Imported000,
        ImportedResearch {
            native_id: 999,
            name: "Castle drill".into(),
            site: SimBuilding::Castle,
            age: SimAge::Castle,
            baseline: ResearchBaseline {
                cost: Stockpile {
                    gold: 80,
                    ..Default::default()
                },
                seconds: 33,
                requirement: Some(ResearchPrerequisites {
                    technologies: SimTech::Wheelbarrow.bit() | SimTech::Fletching.bit(),
                    required: 1,
                }),
            },
            upgrades: vec![],
        },
    );
    set_civ(&mut world, &rules);
    let before = researches(&play_fresh(&world).1);
    assert!(
        !before
            .iter()
            .any(|&(_, tech)| matches!(tech, Tech::Fletching | Tech::Imported000))
    );
    world
        .economy
        .as_mut()
        .unwrap()
        .researched
        .push(Tech::Wheelbarrow);
    assert!(researches(&play_fresh(&world).1).contains(&(600, Tech::Imported000)));
    rules.exclude_pair(SimTech::Imported000, SimTech::Forging);
    set_civ(&mut world, &rules);
    let smith = world
        .buildings
        .iter_mut()
        .find(|b| b.kind == B::Blacksmith)
        .unwrap();
    smith.queued_technologies.push(Tech::Forging);
    assert!(!researches(&play_fresh(&world).1).contains(&(600, Tech::Imported000)));
}

#[test]
fn spies_are_bought_at_the_quoted_price_only_when_there_is_a_target_and_no_report() {
    let researched = aoe_sdk::rules::technologies()
        .into_iter()
        .map(|t| t.tech)
        .filter(|&t| t != Tech::Spies)
        .collect::<Vec<_>>();
    let mut world = town(Age::Imperial, &researched, &[B::Castle]);
    let buys = |w: &FakeWorld| researches(&play_fresh(w).1).contains(&(600, Tech::Spies));
    let eco = world.economy.as_mut().unwrap();
    eco.food = 5000;
    eco.wood = 5000;
    eco.gold = 5000;
    assert!(!buys(&world));
    let report = &mut world.economy.as_mut().unwrap().spies;
    report.targets.push(aoe_sdk::PlayerId(1));
    report.gold = 6000;
    assert!(!buys(&world));
    world.economy.as_mut().unwrap().spies.gold = 2500;
    assert!(buys(&world));
    let mut rules = CivilisationRules::new(1);
    rules.exclude_pair(SimTech::Spies, SimTech::Imported000);
    set_civ(&mut world, &rules);
    world.economy.as_mut().unwrap().researched.push(Tech::Spies);
    assert!(buys(&world));
    world.economy.as_mut().unwrap().spies.kings.push((
        aoe_sdk::PlayerId(1),
        aoe_sdk::TileCoord::new(1, 2),
        100,
    ));
    assert!(!buys(&world));
}

//! The economy cases of `ai/tests/test_logic.py`: villagers, buildings,
//! research and training, decided by `Brain::decide`.
use aoe_sdk::UnitKind;
use aoe_sdk::{Age, BuildingKind, CommandResult, Event, Order, Tech};

use super::{eco, play, play_fresh, researches, sequence_of, trains, with_age};
use crate::tests::fake::{FakeWorld, base, building, order_result};
use crate::view::{Building, Economy};

fn world_with(base: (Vec<crate::view::Unit>, Vec<Building>), economy: Economy) -> FakeWorld {
    let mut world = FakeWorld::new(base.0, base.1);
    world.economy = Some(economy);
    world
}

fn queued(tc: &Building) -> Building {
    Building {
        queue_length: 1,
        idle: false,
        ..tc.clone()
    }
}

#[test]
fn test_loom_then_feudal_age_with_the_queue_drained_first() {
    let world = world_with(base(12), eco(200, 200, 100, 13, 25));
    let (_, seat) = play_fresh(&world);
    assert_eq!(researches(&seat), vec![(500, Tech::Loom)]);

    let (units, mut buildings) = base(22);
    buildings.push(building(600, BuildingKind::Mill, (54, 50)));
    buildings.push(building(601, BuildingKind::LumberCamp, (58, 50)));
    let economy = with_age(eco(600, 200, 0, 23, 30), Age::Dark, &[Tech::Loom]);
    let busy: Vec<Building> = buildings
        .iter()
        .map(|b| {
            if b.kind == BuildingKind::TownCenter {
                queued(b)
            } else {
                b.clone()
            }
        })
        .collect();
    let (_, seat) = play_fresh(&world_with((units.clone(), busy), economy.clone()));
    assert!(researches(&seat).is_empty(), "the queue must drain first");
    assert!(trains(&seat).is_empty(), "and nothing is queued behind it");
    let (_, seat) = play_fresh(&world_with((units, buildings), economy));
    assert_eq!(researches(&seat), vec![(500, Tech::FeudalAge)]);
}

#[test]
fn test_a_refused_spearman_is_replaced_by_militia_until_the_age_changes() {
    let (units, mut buildings) = base(20);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    let economy = with_age(eco(900, 900, 500, 22, 40), Age::Feudal, &[]);
    let world = world_with((units, buildings), economy);
    let (mut brain, seat) = play_fresh(&world);
    let first = trains(&seat)
        .into_iter()
        .find(|t| t.0 == 600)
        .expect("trained");
    assert_eq!(first.1, UnitKind::Spearman);
    let sequence = sequence_of(
        &seat,
        |o| matches!(o, Order::Train { building, .. } if building.0 == 600),
    );
    let refusal = order_result(sequence, CommandResult::RejectedRequiresFeudalAge);
    let seat = play(&world, &mut brain, &[refusal]);
    let second = trains(&seat)
        .into_iter()
        .find(|t| t.0 == 600)
        .expect("trained");
    assert_eq!(second.1, UnitKind::Militia);
    let advanced = [Event::AgeAdvanced { age: Age::Feudal }];
    let seat = play(&world, &mut brain, &advanced);
    let third = trains(&seat)
        .into_iter()
        .find(|t| t.0 == 600)
        .expect("trained");
    assert_eq!(third.1, UnitKind::Spearman);
}

#[test]
fn loom_and_feudal_respect_exclusive_research_at_another_site() {
    for advance in [false, true] {
        let (units, mut buildings) = base(if advance { 22 } else { 12 });
        buildings.push(building(600, BuildingKind::Mill, (54, 50)));
        buildings.push(building(601, BuildingKind::LumberCamp, (58, 50)));
        let (tech, economy) = if advance {
            (
                Tech::FeudalAge,
                with_age(eco(600, 200, 0, 23, 30), Age::Dark, &[Tech::Loom]),
            )
        } else {
            (Tech::Loom, eco(200, 200, 100, 13, 25))
        };
        let mut world = world_with((units, buildings), economy);
        let mut civ = aoe_simulation::civilisation::CivilisationRules::new(1);
        civ.exclude_pair(
            if advance {
                aoe_simulation::Tech::FeudalAge
            } else {
                aoe_simulation::Tech::Loom
            },
            aoe_simulation::Tech::HorseCollar,
        );
        world.civilisation = Some(aoe_sdk::rules::Civilisation::from_rules(civ));
        assert!(researches(&play_fresh(&world).1).contains(&(500, tech)));
        let mill = world.buildings.iter_mut().find(|b| b.id == 600).unwrap();
        mill.queued_technologies.push(Tech::HorseCollar);
        mill.queue_length = 1;
        assert!(!researches(&play_fresh(&world).1).contains(&(500, tech)));
    }
}

#[test]
fn the_age_order_goes_to_the_seats_selected_producer() {
    use aoe_simulation::civilisations::{CivilisationPack, imported::Slots};
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    civ.research.get_mut(&101).unwrap().locations[0].building = 68;
    let rules = civ.compiled(&Slots::default()).unwrap();
    let (units, mut buildings) = base(22);
    buildings.push(building(600, BuildingKind::Mill, (54, 50)));
    buildings.push(building(601, BuildingKind::LumberCamp, (58, 50)));
    let economy = with_age(eco(600, 200, 0, 23, 30), Age::Dark, &[Tech::Loom]);
    let mut world = world_with((units, buildings), economy);
    world.civilisation = Some(aoe_sdk::rules::Civilisation::from_rules(rules));
    assert_eq!(
        researches(&play_fresh(&world).1),
        vec![(600, Tech::FeudalAge)]
    );
}

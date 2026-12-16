//! The economy cases of `ai/tests/test_logic.py`: villagers, buildings,
//! research and training, decided by `Brain::decide`.
use aoe_sdk::{Age, BuildingKind, CommandResult, Event, Order, Tech};
use aoe_sdk::{UnitKind, UnitTask};

use super::{
    builds, built_kinds, eco, play, play_fresh, researches, sequence_of, trains, with_age,
};
use crate::tests::fake::{FakeWorld, base, building, order_result, unit_of};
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
fn saving_for_age_buildings_does_not_survey_the_map() {
    let world = world_with(base(10), eco(0, 0, 0, 11, 25));
    let (_, seat) = play_fresh(&world);
    assert!(built_kinds(&seat).is_empty());
    assert_eq!(world.resource_reads.get(), 0);
}

#[test]
fn camp_hint_still_prefers_a_closer_tree_outside_the_local_square() {
    use crate::tests::fake::node;
    use aoe_sdk::ResourceKind::Wood;

    let mut world = world_with(base(10), eco(0, 120, 0, 11, 25));
    let (x, y) = world.buildings[0].center();
    let closer = (x + 11, y);
    world.nodes = vec![node(1, Wood, (x + 10, y + 10)), node(2, Wood, closer)];
    play_fresh(&world);
    assert!(
        world
            .sites
            .borrow()
            .contains(&(BuildingKind::LumberCamp, closer))
    );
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
fn test_the_army_mix_trains_the_least_represented_unit() {
    let (mut units, mut buildings) = base(20);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    buildings.push(building(601, BuildingKind::ArcheryRange, (64, 50)));
    units.extend((0..6).map(|i| crate::view::Unit {
        task: UnitTask::Moving,
        idle: false,
        ..unit_of(200 + i, UnitKind::Spearman, (55, 55))
    }));
    let economy = with_age(eco(900, 900, 500, 22, 40), Age::Feudal, &[]);
    let (_, seat) = play_fresh(&world_with((units, buildings), economy));
    let trained: std::collections::BTreeMap<u32, UnitKind> = trains(&seat)
        .into_iter()
        .filter(|(b, _)| *b == 600 || *b == 601)
        .collect();
    assert!(matches!(
        trained[&600],
        UnitKind::Spearman | UnitKind::Militia
    ));
    assert!(matches!(
        trained[&601],
        UnitKind::Archer | UnitKind::Skirmisher
    ));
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
fn test_no_unit_is_trained_in_the_dark_age() {
    let (units, mut buildings) = base(20);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    let world = world_with((units, buildings), eco(900, 900, 500, 22, 40));
    let (_, seat) = play_fresh(&world);
    assert!(trains(&seat).iter().all(|(b, _)| *b != 600));
}

#[test]
fn test_the_barracks_is_raised_when_feudal_age_is_queued_or_active() {
    for active in [false, true] {
        let (units, mut buildings) = base(22);
        buildings[0] = Building {
            researching: active.then_some(Tech::FeudalAge),
            queued_technologies: vec![Tech::FeudalAge],
            queue_length: if active { 1 } else { 2 },
            idle: false,
            ..buildings[0].clone()
        };
        buildings.push(building(600, BuildingKind::Mill, (54, 50)));
        buildings.push(building(601, BuildingKind::LumberCamp, (58, 50)));
        let economy = with_age(eco(100, 400, 100, 23, 40), Age::Dark, &[Tech::Loom]);
        let (_, seat) = play_fresh(&world_with((units, buildings), economy));
        assert!(built_kinds(&seat).contains(&BuildingKind::Barracks));
    }
}

#[test]
fn test_feudal_age_adds_a_range_then_a_blacksmith_and_economy_upgrades() {
    let (units, mut buildings) = base(24);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    buildings.push(building(601, BuildingKind::LumberCamp, (58, 56)));
    let economy = with_age(eco(900, 900, 300, 25, 60), Age::Feudal, &[Tech::Loom]);
    let (mut brain, seat) = play_fresh(&world_with(
        (units.clone(), buildings.clone()),
        economy.clone(),
    ));
    assert!(built_kinds(&seat).contains(&BuildingKind::ArcheryRange));
    assert_eq!(researches(&seat), vec![(601, Tech::DoubleBitAxe)]);
    // Finish the second distinct Feudal kind before duplicating production.
    brain.board.plans.clear();
    buildings.push(building(602, BuildingKind::ArcheryRange, (64, 50)));
    brain.board.cooldowns.clear();
    let seat = play(
        &world_with((units.clone(), buildings.clone()), economy.clone()),
        &mut brain,
        &[],
    );
    assert!(built_kinds(&seat).contains(&BuildingKind::Blacksmith));
    brain.board.plans.clear();
    buildings.push(building(603, BuildingKind::Blacksmith, (68, 50)));
    brain.board.cooldowns.clear();
    let seat = play(&world_with((units, buildings), economy), &mut brain, &[]);
    assert!(built_kinds(&seat).contains(&BuildingKind::Barracks));
}

#[test]
fn test_a_world_limit_refusal_keeps_the_site_and_pauses_building() {
    let world = world_with(base(20), eco(900, 900, 500, 20, 25));
    let (mut brain, seat) = play_fresh(&world);
    let site = *builds(&seat).first().expect("a house is raised");
    let sequence = sequence_of(&seat, |o| matches!(o, Order::Build { .. }));
    let refusal = order_result(sequence, CommandResult::RejectedWorldLimit);
    let seat = play(&world, &mut brain, &[refusal]);
    assert!(
        !brain
            .board
            .bad_sites
            .contains(&(format!("{:?}", site.0), site.1.0, site.1.1))
    );
    assert!(builds(&seat).is_empty());
}

#[test]
fn rich_feudal_miners_buy_their_way_out_of_a_timber_shortage() {
    let (units, mut buildings) = base(50);
    buildings.push(building(600, BuildingKind::Mill, (54, 50)));
    buildings.push(building(601, BuildingKind::LumberCamp, (58, 50)));
    let economy = with_age(eco(2000, 175, 5000, 51, 65), Age::Feudal, &[Tech::Loom]);
    let (_, seat) = play_fresh(&world_with(
        (units.clone(), buildings.clone()),
        economy.clone(),
    ));
    assert!(built_kinds(&seat).contains(&BuildingKind::Market));
    assert!(!built_kinds(&seat).contains(&BuildingKind::Barracks));
    buildings.push(building(602, BuildingKind::Market, (60, 55)));
    let (_, seat) = play_fresh(&world_with(
        (units, buildings),
        Economy { wood: 0, ..economy },
    ));
    assert!(seat.orders.iter().any(|o| matches!(
        o,
        Order::MarketBuy {
            resource: aoe_sdk::TradeResource::Wood,
            ..
        }
    )));
}

#[test]
fn wooded_feudal_miners_fund_barracks_first() {
    let (units, mut buildings) = base(50);
    buildings.push(building(600, BuildingKind::Mill, (54, 50)));
    buildings.push(building(601, BuildingKind::LumberCamp, (58, 50)));
    let economy = with_age(eco(2000, 175, 5000, 51, 65), Age::Feudal, &[Tech::Loom]);
    let mut world = world_with((units, buildings), economy);
    world.nodes.push(crate::tests::fake::node(
        700,
        aoe_sdk::ResourceKind::Wood,
        (62, 52),
    ));
    let (_, seat) = play_fresh(&world);
    assert!(built_kinds(&seat).contains(&BuildingKind::Barracks));
    assert!(!built_kinds(&seat).contains(&BuildingKind::Market));
}

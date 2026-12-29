//! What `Brain::decide` does before the managers: the peak stats and `absorb`
//! (`ai/aoe_ai/brain.py`), against fake worlds.
use aoe_sdk::{Age, BuildingKind, CommandResult, EntityId, Event, Order, UnitKind};

use super::fake::{FakeWorld, Recorder, base, building, economy, order_result};
use crate::blackboard::Tracked;
use crate::brain::Brain;
use crate::config::Config;
use crate::context::Context;
use crate::view::Economy;

pub fn decide(brain: &mut Brain, world: &FakeWorld, events: &[Event]) -> Recorder {
    let mut seat = Recorder::default();
    brain.decide(world, events, &mut seat);
    seat
}

/// `brain.absorb(ctx)` alone, as the Python tests call it: the verdicts and
/// events of one decision, without the managers acting on the world.
pub fn absorb(brain: &mut Brain, world: &FakeWorld, events: &[Event]) {
    let mut seat = Recorder::default();
    let mut ctx = Context::new(world, events, &mut brain.board, &brain.config, &mut seat);
    crate::brain::absorb(&mut ctx);
}

pub fn tracked(name: &str, order: Order, tick: u64) -> Tracked {
    Tracked {
        name: name.into(),
        order,
        tick,
    }
}

fn brain() -> Brain {
    Brain::new(Config::default())
}

fn gather(unit: u32, resource: u64) -> Order {
    Order::Gather {
        unit: EntityId(unit),
        resource,
    }
}

#[test]
fn a_refused_resource_is_never_tried_again() {
    let (units, buildings) = base(3);
    let world = FakeWorld::new(units, buildings);
    let mut brain = brain();
    brain
        .board
        .tracked
        .insert(1, tracked("gather", gather(1, 7), 90));
    decide(
        &mut brain,
        &world,
        &[order_result(1, CommandResult::RejectedInvalidResource)],
    );
    assert!(brain.board.bad_resources.contains(&7));
}

#[test]
fn a_refused_spearman_is_replaced_until_the_age_changes() {
    let (units, mut buildings) = base(20);
    buildings.push(building(600, BuildingKind::Barracks, (60, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(Economy {
        age: Age::Feudal,
        ..economy()
    });
    let mut brain = brain();
    let train = Order::Train {
        building: EntityId(600),
        kind: UnitKind::Spearman,
    };
    brain.board.tracked.insert(1, tracked("train", train, 90));
    let refusal = order_result(1, CommandResult::RejectedRequiresFeudalAge);
    decide(&mut brain, &world, &[refusal]);
    assert_eq!(brain.board.blocked_units.len(), 1);
    decide(
        &mut brain,
        &world,
        &[Event::AgeAdvanced { age: Age::Feudal }],
    );
    assert!(brain.board.blocked_units.is_empty());
}

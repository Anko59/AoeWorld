//! `ai/tests/test_bridges.py`: the optional local crossing heuristic.
use aoe_sdk::{Age, BuildingKind, UnitKind};

use crate::blackboard::Blackboard;

use crate::config::Config;
use crate::play::bridges::BridgeManager;
use crate::tests::fake::{
    FakeWorld, Recorder, base, economy, foreign_building, unit_of, with_context,
};
use crate::view::Economy;

/// `setup`: a militia west of a river, an enemy Town Center east of it, and a
/// bridge site across the river at (65, 50)-(70, 50).
fn setup(stone: u32) -> FakeWorld {
    let (mut units, buildings) = base(2);
    units.push(unit_of(200, UnitKind::Militia, (60, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(Economy {
        wood: 500,
        stone,
        age: Age::Feudal,
        ..economy()
    });
    world.enemy_buildings = vec![foreign_building(900, BuildingKind::TownCenter, (90, 50))];
    world.route_fn = Some(Box::new(|from, to| (to.0 <= 65).then(|| vec![from, to])));
    world.frontier_fn = Some(Box::new(|_, _| Some((65, 50))));
    world.bridge_site_fn = Some(Box::new(|_, _| Some(((65, 50), (70, 50)))));
    world
}

fn enabled() -> Config {
    Config::default()
}

fn bridges_of(world: &FakeWorld, config: &Config) -> Recorder {
    let mut board = Blackboard::default();
    let (done, seat) = with_context(world, &[], &mut board, config, |ctx| {
        BridgeManager::default().step(ctx)
    });
    done.expect("the order budget holds");
    seat
}

fn castle(mut world: FakeWorld) -> FakeWorld {
    world.economy = world.economy.map(|e| Economy {
        age: Age::Castle,
        ..e
    });
    world
}

#[test]
fn test_a_castle_age_seat_bridges_to_a_target_across_the_water() {
    let seat = bridges_of(&castle(setup(200)), &enabled());
    assert_eq!(seat.bridges().len(), 1);
}

//! `ai/tests/test_naval.py`: river decisions use public terrain knowledge and
//! keep the navy small. The two economy cases of that file (a villager picks
//! shore fish, villagers leave deep fish for ships) belong to the food code
//! and are ported with the economy tests.
use aoe_sdk::{Age, BuildingKind, ResourceKind, UnitKind};

use super::{Kingdom, Sent, scene};
use crate::play::naval::NavalManager;
use crate::tests::fake::{FakeWorld, base, building, economy, enemy, node, unit_of};
use crate::view::{Building, Economy, Unit};

mod coast;
mod landing;

/// `river_world`: a seven-tile river (x 56 to 62). Our villagers reach the
/// west bank, but neither the water nor the east bank.
fn river_world(units: Option<Vec<Unit>>, docks: Vec<Building>, tick: u64) -> FakeWorld {
    let (villagers, mut buildings) = base(4);
    buildings.extend(docks);
    let mut world = FakeWorld::new(units.unwrap_or(villagers), buildings);
    world.economy = Some(Economy {
        food: 500,
        wood: 1000,
        gold: 500,
        population: 5,
        population_cap: 30,
        age: Age::Feudal,
        ..economy()
    });
    world.nodes = vec![
        node(700, ResourceKind::Food, (56, 52)),
        node(701, ResourceKind::Food, (59, 52)),
    ];
    world.tick = tick;
    world.passable_fn = Some(Box::new(|(x, _)| Some(!(56..=62).contains(&x))));
    world.route_fn = Some(Box::new(|(x, y), (tx, ty)| {
        (x <= 55 && tx <= 55).then(|| vec![(x, y), (tx, ty)])
    }));
    world
}

fn dock(queue: usize) -> Building {
    Building {
        queue_length: queue,
        idle: queue == 0,
        ..building(600, BuildingKind::Dock, (55, 50))
    }
}

fn step(realm: &mut Kingdom) {
    let mut ctx = realm.ctx();
    NavalManager::default()
        .step(&mut ctx)
        .expect("the order budget holds");
}

fn galley_enemy(realm: &mut Kingdom) {
    realm.world.enemies = vec![enemy(999, UnitKind::Galley, (65, 55))];
}

#[test]
fn test_known_river_food_prompts_one_dock_and_no_duplicate_plan() {
    let mut realm = scene(river_world(None, vec![], 100));
    step(&mut realm);
    let docks = realm
        .tape()
        .orders()
        .builds()
        .into_iter()
        .filter(|(kind, _)| *kind == BuildingKind::Dock)
        .count();
    assert_eq!(docks, 1);
    assert!(
        realm
            .world
            .sites
            .borrow()
            .iter()
            .any(|site| site.0 == BuildingKind::Dock)
    );
    realm.world.tick = 110;
    step(&mut realm);
    assert_eq!(realm.tape().orders().builds().len(), 1);
}

#[test]
fn test_fishing_ship_works_river_food_and_galleys_stop_at_two() {
    let fishing = unit_of(200, UnitKind::FishingShip, (59, 50));
    let mut realm = scene(river_world(Some(vec![fishing.clone()]), vec![dock(0)], 100));
    galley_enemy(&mut realm);
    step(&mut realm);
    let orders = realm.tape().orders();
    assert!(
        !orders.gathers().is_empty(),
        "the Fishing Ship needs a river fishing order"
    );
    assert_eq!(orders.gathers()[0].0, fishing.id);
    assert!([700, 701].contains(&orders.gathers()[0].1));
    assert_eq!(orders.trains(), vec![(600, UnitKind::Galley)]);

    let mut fleet = vec![fishing];
    fleet.extend((0..2).map(|i| unit_of(201 + i, UnitKind::Galley, (59, 50 + i as i32))));
    let mut full = scene(river_world(Some(fleet), vec![dock(0)], 100));
    step(&mut full);
    assert!(full.tape().orders().trains().is_empty());
}

#[test]
fn the_fleet_shares_a_survey_and_notices_new_fish_after_a_refusal() {
    use crate::tests::fake::order_result;
    use aoe_sdk::CommandResult::RejectedUnreachable;

    let boats = (200..202)
        .map(|id| unit_of(id, UnitKind::FishingShip, (59, 50)))
        .collect();
    let mut world = river_world(Some(boats), vec![dock(0)], 100);
    world.nodes.truncate(1);
    let mut realm = scene(world);
    step(&mut realm);
    assert_eq!(realm.world.resource_reads.get(), 1);
    let events = [
        order_result(1, RejectedUnreachable),
        order_result(2, RejectedUnreachable),
    ];
    crate::brain::absorb(&mut realm.ctx_with(&events));
    realm.world.tick += 100;
    realm.world.units.pop();
    realm
        .world
        .nodes
        .push(node(702, ResourceKind::Food, (62, 54)));
    step(&mut realm);
    assert_eq!(
        realm.tape().orders().gathers(),
        [(200, 700), (201, 700), (200, 702)]
    );
    assert!(!realm.board.gather_retries.contains_key(&201));
}

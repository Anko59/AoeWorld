//! Who is sent when raiders come near a town while another one is raided.
use aoe_sdk::{BuildingKind, EntityId, Order, UnitKind};

use super::{raider, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, base, building, enemy, soldier};
use crate::view::{Tile, Unit};

/// A realm whose first town fights raider 800, and the corner of a square of
/// eight tiles inside its second town, where `soldiers` stand.
fn second_town(soldiers: &[(u32, Tile)]) -> (FakeWorld, Blackboard, Tile) {
    let (mut units, mut buildings) = base(3);
    let town = building(600, BuildingKind::TownCenter, (145, 150));
    let (x, y) = town.center();
    let corner = (x.div_euclid(8) * 8, y.div_euclid(8) * 8);
    buildings.push(town);
    units.push(soldier(300, (59, 52)));
    units.extend(
        soldiers
            .iter()
            .map(|&(id, at)| soldier(id, offset(corner, at))),
    );
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (61, 52))];
    let mut board = Blackboard::default();
    let first = step(&world, &[], &mut board, &Config::default());
    assert_eq!(first.attacks(), vec![(300, 800)]);
    world.tick += 1;
    (world, board, corner)
}

fn offset(corner: Tile, by: Tile) -> Tile {
    (corner.0 + by.0, corner.1 + by.1)
}

fn pikeman(id: u32, at: Tile) -> Unit {
    enemy(id, UnitKind::Pikeman, at)
}

/// The orders of the second town: everything but the fight of the first.
fn sent(world: &FakeWorld, board: &mut Blackboard) -> Vec<(u32, u32)> {
    let mut attacks = step(world, &[], board, &Config::default()).attacks();
    attacks.retain(|&(_, target)| target != 800);
    attacks.sort_unstable();
    attacks
}

#[test]
fn each_raider_gets_the_nearest_soldier_who_is_still_free() {
    let (mut world, mut board, corner) =
        second_town(&[(301, (1, 1)), (302, (3, 1)), (303, (-6, 1)), (304, (-7, 1))]);
    // 304 attacks 803 already, so nobody else is sent against it.
    let attacker = world.units.iter_mut().find(|unit| unit.id == 304);
    attacker
        .expect("304 stands in the second town")
        .attack_target = Some(803);
    world.enemies.extend([
        pikeman(801, offset(corner, (4, 1))),
        pikeman(802, offset(corner, (5, 1))),
        pikeman(803, offset(corner, (6, 1))),
    ]);

    let mut pairs = sent(&world, &mut board);

    pairs.sort_unstable_by_key(|&(_, target)| target);
    let targets: Vec<u32> = pairs.iter().map(|&(_, target)| target).collect();
    let mut soldiers: Vec<u32> = pairs.iter().map(|&(unit, _)| unit).collect();
    soldiers.sort_unstable();
    assert_eq!(targets, [801, 802]);
    assert_eq!(soldiers, [301, 302]);
}

#[test]
fn a_square_without_a_way_is_asked_once_and_the_next_square_sends() {
    let (mut world, mut board, corner) =
        second_town(&[(301, (1, 1)), (302, (2, 1)), (303, (3, 1)), (304, (-7, 1))]);
    let target = offset(corner, (6, 1));
    world.enemies.push(pikeman(801, target));
    world.route_fn = Some(Box::new(move |from, to| {
        (from.0 < corner.0).then(|| FakeWorld::straight(from, to))
    }));
    world.reachability_queries.borrow_mut().clear();

    assert_eq!(sent(&world, &mut board), [(304, 801)]);

    let stands = [1, 2, 3].map(|x| offset(corner, (x, 1)));
    let asked: Vec<_> = world
        .reachability_queries
        .borrow()
        .iter()
        .filter(|(from, to)| *to == target && stands.contains(from))
        .copied()
        .collect();
    assert_eq!(asked, [(stands[2], target)]);
}

#[test]
fn the_next_soldier_of_a_square_goes_when_the_nearest_may_not() {
    let (mut world, mut board, corner) = second_town(&[(301, (3, 1)), (302, (1, 1))]);
    world.enemies.push(pikeman(801, offset(corner, (6, 1))));
    board.cool("attack:301:801", world.tick, 1_000);

    assert_eq!(sent(&world, &mut board), [(302, 801)]);
}

/// The brain of a loaded game starts empty: it takes over who is inside, once.
#[test]
fn a_loaded_realm_lets_out_the_villagers_it_had_sheltered() {
    let (units, mut buildings) = base(1);
    let (center, inside) = (buildings[0].id, 77);
    buildings[0].garrison_capacity = 15;
    buildings[0].garrison = vec![
        (inside, UnitKind::Villager, 20, 25),
        (90, UnitKind::Steward, 50, 50),
        (91, UnitKind::King, 75, 75),
    ];
    let mut world = FakeWorld::new(units, buildings);
    let mut board = Blackboard::default();
    let cfg = Config::default();
    let out = |unit| Order::Ungarrison {
        building: EntityId(center),
        unit: Some(EntityId(unit)),
    };
    world.enemies = vec![raider(800, (55, 53))];
    let threatened = step(&world, &[], &mut board, &cfg).orders;
    assert!(!threatened.contains(&out(inside)));
    world.enemies.clear();
    world.tick += 20 * 9;
    let calm = step(&world, &[], &mut board, &cfg).orders;
    assert!(calm.contains(&out(inside)));
    assert!(!calm.contains(&out(90)));
    assert!(!calm.contains(&out(91)));
    assert!(!calm.iter().any(|order| matches!(order,
        Order::Delete { entities } if entities.contains(&EntityId(center))
    )));
    // Later on an office of the game shelters its own villagers, and lets them out itself.
    world.buildings[0].garrison = vec![(78, UnitKind::Villager, 20, 25)];
    world.tick += 20 * 60;
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&out(78))
    );
}

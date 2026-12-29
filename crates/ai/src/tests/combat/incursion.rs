use aoe_sdk::{BuildingKind, EntityId, Order, UnitKind, UnitTask};

use super::{raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::tests::fake::{
    FakeWorld, base, building, enemy, foreign_building, marching, soldier, under_attack, with_task,
};

#[test]
fn cached_unreachable_raiders_do_not_starve_the_next_defence_target() {
    let (mut units, buildings) = base(3);
    units.push(soldier(300, (76, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = (0..5)
        .map(|id| raider(800 + id, (54 + id as i32, 52)))
        .collect();
    world.enemies.push(raider(805, (67, 52)));
    world.route_fn = Some(Box::new(|from, to| {
        (to.0 > 62).then(|| FakeWorld::straight(from, to))
    }));
    let (mut board, cfg) = (Blackboard::default(), Config::default());
    assert!(step(&world, &[], &mut board, &cfg).attacks().is_empty());
    world.tick += 10;

    assert!(
        step(&world, &[], &mut board, &cfg)
            .attacks()
            .contains(&(300, 805))
    );
}

#[test]
fn a_visible_push_recalls_a_marching_army_before_the_first_hit() {
    let (mut units, buildings) = base(3);
    units.push(marching(300, (109, 52)));
    units.push(soldier(301, (59, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (68, 52)), raider(801, (69, 52))];

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert!(sent.attacks().contains(&(301, 800)));
    assert!(sent.formation_moves().iter().any(|order| order.0 == [300]));
}

#[test]
fn a_second_town_intercepts_its_raider_while_the_first_defence_continues() {
    let (mut units, mut buildings) = base(3);
    buildings.push(building(600, BuildingKind::TownCenter, (145, 150)));
    units.push(soldier(300, (59, 52)));
    units.push(soldier(301, (143, 148)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (61, 52))];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    let first = step(&world, &[], &mut board, &cfg);
    assert!(first.attacks().contains(&(300, 800)));
    let first_raid = board.raid_tile;

    world
        .enemies
        .push(enemy(801, UnitKind::Pikeman, (150, 150)));
    world.tick += 1;
    let second = step(&world, &[], &mut board, &cfg);

    assert!(second.attacks().contains(&(301, 801)));
    assert!(
        second
            .formation_moves()
            .iter()
            .all(|(soldiers, ..)| !soldiers.contains(&301))
    );
    assert_eq!(board.raid_tile, first_raid);
}

#[test]
fn a_raided_worker_shelters_even_with_no_army_and_releases_after_the_raid() {
    let (mut units, mut buildings) = base(1);
    units[0] = with_task(units[0].clone(), UnitTask::Gathering);
    let center = buildings[0].id;
    buildings[0].garrison_capacity = 15;
    let worker = units[0].id;
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (55, 53))];
    let hit = under_attack(worker, Some(800), false, (54, 53));
    let mut board = Blackboard::default();
    let cfg = Config::default();
    let garrison = Order::Garrison {
        unit: EntityId(worker),
        building: EntityId(center),
    };

    assert!(
        step(&world, &[hit], &mut board, &cfg)
            .orders
            .contains(&garrison)
    );
    world.tick += 10;
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&garrison)
    );
    world.units.clear();
    world.buildings[0].garrison = vec![
        (worker, UnitKind::Villager, 20, 25),
        (90, UnitKind::Steward, 50, 50),
    ];
    let release = Order::Ungarrison {
        building: EntityId(center),
        unit: Some(EntityId(worker)),
    };
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&release)
    );

    world.enemies.clear();
    world.tick += 20 * 9;
    assert!(
        step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&release)
    );
}

#[test]
fn a_confirmed_raid_clearance_survives_the_camera_leaving() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let mut attacker_base = foreign_building(901, BuildingKind::TownCenter, (120, 55));
    attacker_base.owner = 2;
    world.enemy_buildings = vec![attacker_base];
    let raider = raider(800, (66, 52));
    let contact = raider.tile();
    world.enemies = vec![raider];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);
    assert_eq!(board.stats.get("counter_attacks_launched"), None);

    world.visibility_fn = Some(Box::new(move |tile| {
        if tile == contact {
            aoe_sdk::Visibility::Explored
        } else {
            aoe_sdk::Visibility::Visible
        }
    }));
    world.tick = board.raid_until as u64 + 1;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.attack_target, Some(901));
    assert!(sent.formation_moves().iter().any(|order| order.3));
    assert_eq!(board.stats.get("counter_attacks_launched"), Some(&1));
}

#[test]
fn a_raider_returning_invalidates_the_earlier_clearance() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let raider = raider(800, (66, 52));
    world.enemies = vec![raider.clone()];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);
    world.enemies.push(raider);
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.visibility_fn = Some(Box::new(|_| aoe_sdk::Visibility::Explored));
    world.tick = board.raid_until as u64 + 1;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.counter_owner, None);
    assert!(sent.formation_moves().is_empty());
}

#[test]
fn retaliation_uses_the_raiders_reachable_base_when_the_closer_one_is_cut_off() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (66, 52))];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    let mut island = foreign_building(900, BuildingKind::TownCenter, (72, 50));
    island.owner = 2;
    let mut mainland = foreign_building(901, BuildingKind::TownCenter, (110, 50));
    mainland.owner = 2;
    let cut_off = island.center();
    world.enemy_buildings = vec![island, mainland];
    world.route_fn = Some(Box::new(move |from, to| {
        (to != cut_off).then(|| FakeWorld::straight(from, to))
    }));
    world.enemies.clear();
    world.tick += 20 * 9;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.attack_target, Some(901));
    assert!(sent.formation_moves().iter().any(|o| o.3));
}

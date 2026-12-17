//! A navy can contest commerce before an opponent builds its first warship.
use aoe_sdk::{BuildingKind, CommandResult, EntityId, Order, UnitKind, Visibility};

use super::{Kingdom, Sent, dock, river_world, scene, step};
use crate::brain::absorb;
use crate::tests::fake::{enemy, foreign_building, order_result, unit_of};

fn galley() -> Kingdom {
    let warship = unit_of(200, UnitKind::Galley, (59, 50));
    let mut world = river_world(Some(vec![warship]), vec![], 100);
    world.nodes.clear();
    scene(world)
}

fn attack(id: u32) -> Order {
    Order::Attack {
        unit: EntityId(200),
        target: EntityId(id),
    }
}

#[test]
fn hostile_shipping_or_a_visible_port_breaks_the_deadlock() {
    for kind in [
        UnitKind::FishingShip,
        UnitKind::TransportShip,
        UnitKind::TradeCog,
    ] {
        let mut world = river_world(None, vec![dock(0)], 100);
        world.nodes.clear();
        world.enemies.push(enemy(300, kind, (59, 60)));
        let mut realm = scene(world);
        step(&mut realm);
        assert_eq!(
            realm.tape().orders().trains(),
            [(600, UnitKind::Galley)],
            "{kind:?}"
        );
    }
    let mut world = river_world(None, vec![dock(0)], 100);
    world.nodes.clear();
    let mut port = foreign_building(400, BuildingKind::Dock, (55, 80));
    port.visible = false;
    world.enemy_buildings.push(port);
    world
        .enemies
        .push(enemy(300, UnitKind::FishingShip, (59, 200)));
    let mut realm = scene(world);
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.enemy_buildings[0].visible = true;
    step(&mut realm);
    assert_eq!(realm.tape().orders().trains(), [(600, UnitKind::Galley)]);
}

#[test]
fn focus_warships_then_raid_commerce_when_the_server_refuses_an_approach() {
    let mut realm = galley();
    realm.world.enemies = vec![
        enemy(300, UnitKind::FishingShip, (59, 51)),
        enemy(301, UnitKind::FireShip, (59, 53)),
        enemy(302, UnitKind::Villager, (55, 50)),
    ];
    step(&mut realm);
    realm.world.tick += realm.ticks(4);
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(301)], "verdict pending");
    absorb(&mut realm.ctx_with(&[order_result(1, CommandResult::RejectedUnreachable)]));
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(301), attack(300)]);
}

#[test]
fn defend_the_shore_without_a_dock_but_leave_inland_targets_alone() {
    let mut realm = galley();
    realm.world.enemies = vec![enemy(300, UnitKind::Villager, (40, 50))];
    let mut port = foreign_building(301, BuildingKind::Dock, (55, 61));
    port.visible = false;
    realm.world.enemy_buildings.push(port);
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.enemies[0].x = 55;
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(300)]);
}

#[test]
fn distant_enemy_ship_needs_a_water_approach_but_a_shot_across_land_does_not() {
    let mut realm = galley();
    realm
        .world
        .enemies
        .push(enemy(300, UnitKind::Galley, (59, 70)));
    realm.world.passable_fn = Some(Box::new(|(_, y)| Some(y == 52)));
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.enemies[0].y = 55;
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(300)]);
}

#[test]
fn neither_scout_nor_attack_across_a_dry_diagonal_corner() {
    let mut realm = galley();
    realm.world.passable_fn = Some(Box::new(|(x, y)| Some(x - y != 9)));
    realm.world.visibility_fn = Some(Box::new(|(x, _)| {
        if (53..=65).contains(&x) {
            Visibility::Visible
        } else {
            Visibility::Unexplored
        }
    }));
    realm
        .world
        .enemies
        .push(enemy(300, UnitKind::Galley, (65, 56)));
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
}

#[test]
fn a_dock_across_a_narrow_channel_blocks_scouting_and_pursuit() {
    let mut realm = galley();
    realm.world.passable_fn = Some(Box::new(|(x, _)| Some(x != 59)));
    realm.world.visibility_fn = Some(Box::new(|(_, y)| {
        if y > 64 {
            Visibility::Unexplored
        } else {
            Visibility::Visible
        }
    }));
    realm
        .world
        .enemies
        .push(enemy(300, UnitKind::Galley, (59, 64)));
    let mut dock = crate::tests::fake::building(5000, BuildingKind::Dock, (58, 53));
    dock.complete = false;
    realm.world.buildings.push(dock);
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.buildings.pop();
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(300)]);
}

#[test]
fn follow_a_river_bank_to_bombard_a_visible_lumber_camp() {
    let mut realm = galley();
    realm
        .world
        .enemy_buildings
        .push(foreign_building(300, BuildingKind::LumberCamp, (52, 65)));
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(300)]);
}

#[test]
fn support_ships_respect_minimum_range_and_do_not_chase_workers_inland() {
    let mut realm = galley();
    realm.world.units[0].kind = UnitKind::CannonGalleon;
    realm.world.enemies = vec![
        enemy(300, UnitKind::Galley, (59, 51)),
        enemy(301, UnitKind::Villager, (45, 50)),
        enemy(302, UnitKind::Villager, (47, 50)),
    ];
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(302)]);
}

#[test]
fn a_second_ship_in_contact_takes_priority_over_scouting_under_the_normal_budget() {
    let mut realm = galley();
    realm
        .world
        .units
        .push(unit_of(201, UnitKind::WarGalley, (59, 80)));
    realm
        .world
        .enemies
        .push(enemy(300, UnitKind::Villager, (55, 80)));
    realm.world.visibility_fn = Some(Box::new(|(_, y)| {
        if y < 44 {
            Visibility::Unexplored
        } else {
            Visibility::Visible
        }
    }));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ctx.order_limit = 1;
    let _ = super::NavalManager::default().step(&mut ctx);
    assert_eq!(
        tape.orders(),
        [Order::Attack {
            unit: EntityId(201),
            target: EntityId(300),
        }]
    );
}

#[test]
fn fire_on_a_visible_dock_but_do_not_interrupt_active_orders() {
    let mut realm = galley();
    realm
        .world
        .enemy_buildings
        .push(foreign_building(301, BuildingKind::Dock, (55, 70)));
    realm.world.units[0].moving = true;
    step(&mut realm);
    realm.world.units[0].moving = false;
    realm.world.units[0].attack_target = Some(302);
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.units[0].attack_target = None;
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(301)]);
}

#[test]
fn scout_around_a_right_angle_to_reach_the_unexplored_bank() {
    let mut realm = galley();
    realm.world.passable_fn = Some(Box::new(|(x, y)| {
        Some(!((x == 59 && (50..=54).contains(&y)) || (y == 54 && x >= 59)))
    }));
    realm.world.visibility_fn = Some(Box::new(|(x, _)| {
        if x > 64 {
            Visibility::Unexplored
        } else {
            Visibility::Visible
        }
    }));
    step(&mut realm);
    assert_eq!(realm.tape().orders().moves(), [(200, (64, 54))]);
}

#[test]
fn scout_to_the_last_known_water_tile_only_over_an_unbroken_channel() {
    let mut realm = galley();
    realm.world.visibility_fn = Some(Box::new(|(_, y)| {
        if y > 57 {
            Visibility::Unexplored
        } else {
            Visibility::Visible
        }
    }));
    realm.world.passable_fn = Some(Box::new(|(x, y)| Some(x != 59 || y == 54)));
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.passable_fn = Some(Box::new(|(x, _)| Some(x != 59)));
    realm.world.tick += realm.ticks(31);
    step(&mut realm);
    assert_eq!(realm.tape().orders().moves(), [(200, (59, 57))]);
    absorb(&mut realm.ctx_with(&[order_result(1, CommandResult::RejectedUnreachable)]));
    realm.world.tick += realm.ticks(4);
    step(&mut realm);
    assert_eq!(realm.tape().orders().len(), 1);
}

#[test]
fn cannon_galleon_checks_the_near_edge_of_a_dock() {
    let mut realm = galley();
    realm.world.units[0] = unit_of(200, UnitKind::CannonGalleon, (10, 10));
    realm
        .world
        .enemy_buildings
        .push(foreign_building(301, BuildingKind::Dock, (13, 10)));
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
    realm.world.enemy_buildings[0].x += 1;
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(301)]);
}

#[test]
fn galley_can_sail_beside_a_fish_trap() {
    let mut realm = galley();
    realm.world.buildings.push(crate::tests::fake::building(
        5000,
        BuildingKind::FishTrap,
        (59, 53),
    ));
    realm
        .world
        .enemies
        .push(enemy(300, UnitKind::Galley, (59, 64)));
    step(&mut realm);
    assert_eq!(realm.tape().orders(), [attack(300)]);
}

#[test]
fn a_walled_ford_blocks_pursuit() {
    let mut realm = galley();
    for x in 56..=62 {
        realm.world.buildings.push(crate::tests::fake::building(
            5000 + x as u32,
            BuildingKind::PalisadeWall,
            (x, 53),
        ));
    }
    realm
        .world
        .enemies
        .push(enemy(300, UnitKind::Galley, (59, 64)));
    step(&mut realm);
    assert!(realm.tape().orders().is_empty());
}

#[test]
fn scout_past_a_river_bend_that_no_straight_line_follows() {
    let mut realm = galley();
    // A one-tile river runs south, east, then north into unexplored water.
    realm.world.passable_fn = Some(Box::new(|(x, y)| {
        let wet = (x == 59 && (50..=60).contains(&y))
            || (y == 60 && (59..=65).contains(&x))
            || (x == 65 && (40..=60).contains(&y));
        Some(!wet)
    }));
    realm.world.visibility_fn = Some(Box::new(|(_, y)| {
        if y < 41 {
            Visibility::Unexplored
        } else {
            Visibility::Visible
        }
    }));
    step(&mut realm);
    let orders = realm.tape().orders();
    assert!(
        matches!(orders.as_slice(), [Order::Move { unit, to }] if unit.0 == 200 && (to.x, to.y) == (65, 41)),
        "{orders:?}"
    );
}

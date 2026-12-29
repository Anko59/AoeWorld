//! A navy can contest commerce before an opponent builds its first warship.
use aoe_sdk::{BuildingKind, Order, UnitKind, Visibility};

use super::{Kingdom, Sent, dock, river_world, scene, step};

use crate::tests::fake::{enemy, foreign_building, unit_of};

fn galley() -> Kingdom {
    let warship = unit_of(200, UnitKind::Galley, (59, 50));
    let mut world = river_world(Some(vec![warship]), vec![], 100);
    world.nodes.clear();
    scene(world)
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

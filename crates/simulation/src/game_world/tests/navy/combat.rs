use super::*;

#[test]
fn galley_hits_a_shore_unit_without_beaching_or_chasing_onto_land() {
    let mut world = coast();
    let (land, water) = bank(&world);
    let start = TileCoord::new(water.x + 3, water.y);
    let galley = ship(&mut world, UnitKind::Galley, start, 0);
    let victim = world.spawn_villager(PlayerId(1), at(land)).unwrap();
    let before = world.unit(victim).unwrap().hp;
    world.issue_attack(PlayerId(0), galley, victim).unwrap();
    assert_eq!(world.counters()["naval_weapon_hits"], 0);
    for _ in 0..40 {
        // The ranged-hit escape reaction must not turn this firing-position
        // regression into a chase; the owner explicitly keeps this target here.
        world.issue_stop(PlayerId(1), victim).unwrap();
        world.advance();
    }
    assert!(world.unit(victim).unwrap().hp < before);
    assert!(world.counters()["naval_weapon_hits"] > 0);
    assert_eq!(world.unit(galley).unwrap().position, at(start));
    assert!(world.movement_order(galley).is_none());
}

#[test]
fn transport_has_no_attack_and_enemy_naval_orders_require_ownership() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let transport = ship(&mut world, UnitKind::TransportShip, water, 0);
    let galley = ship(
        &mut world,
        UnitKind::Galley,
        TileCoord::new(water.x + 1, water.y),
        1,
    );
    assert_eq!(
        world.issue_attack(PlayerId(0), transport, galley),
        Err(EconomyError::WrongUnitKind)
    );
    assert_eq!(
        world.issue_attack(PlayerId(0), galley, transport),
        Err(EconomyError::NotOwner)
    );
}

#[test]
fn fire_ship_uses_the_dat_range_of_two_and_a_half_tiles() {
    for (distance, in_range) in [(2560, true), (2561, false)] {
        let mut world = coast();
        let (_, water) = bank(&world);
        let origin = at(TileCoord::new(water.x + 3, water.y));
        let attacker = world
            .spawn_kind(PlayerId(0), UnitKind::FireShip, origin)
            .unwrap();
        let target = world
            .spawn_kind(
                PlayerId(1),
                UnitKind::FishingShip,
                WorldPosition::new(origin.x + distance, origin.y),
            )
            .unwrap();
        world.issue_attack(PlayerId(0), attacker, target).unwrap();
        assert_eq!(
            world.movement_order(attacker).is_none(),
            in_range,
            "distance {distance}"
        );
    }
}

#[test]
fn a_galley_attack_move_fights_and_resumes_its_water_route() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let galley = ship(&mut world, UnitKind::Galley, water, 0);
    let target = ship(
        &mut world,
        UnitKind::FishingShip,
        TileCoord::new(water.x + 4, water.y + 2),
        1,
    );
    let end = at(TileCoord::new(water.x + 12, water.y));
    world.issue_attack_move(galley, end).unwrap();
    let mut attacked = false;
    for _ in 0..1_300 {
        world.advance();
        attacked |= world
            .unit(galley)
            .is_some_and(|u| u.attack_target == Some(target));
    }
    assert!(attacked, "the Galley obeys the engage part of the order");
    assert_eq!(world.unit(galley).unwrap().position, end);
}

#[test]
fn galley_attack_move_keeps_its_marker_and_queue_through_combat() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let galley = ship(&mut world, UnitKind::Galley, water, 0);
    let target = ship(
        &mut world,
        UnitKind::FishingShip,
        TileCoord::new(water.x + 4, water.y + 2),
        1,
    );
    let end = at(TileCoord::new(water.x + 12, water.y));
    let next = at(TileCoord::new(water.x + 14, water.y));
    world.issue_attack_move(galley, end).unwrap();
    world.issue_queued_move(galley, next).unwrap();
    let expected = vec![(end, true), (next, false)];
    assert_eq!(world.move_waypoints(galley), expected);
    let mut attacked = false;
    for _ in 0..1_500 {
        world.advance();
        if world.unit(galley).unwrap().attack_target == Some(target) {
            attacked = true;
            assert_eq!(world.move_waypoints(galley), expected);
        }
    }
    assert!(attacked);
    assert_eq!(world.unit(galley).unwrap().position, next);
}

#[test]
fn galley_patrol_turns_back_and_stop_clears_the_route() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let galley = ship(&mut world, UnitKind::Galley, water, 0);
    let start = world.unit(galley).unwrap().position;
    let end = at(TileCoord::new(water.x + 5, water.y));
    world.issue_patrol(PlayerId(0), galley, end).unwrap();
    let mut furthest = start.x;
    let mut returned = false;
    for _ in 0..300 {
        world.advance();
        let unit = world.unit(galley).unwrap();
        furthest = furthest.max(unit.position.x);
        returned |= furthest >= end.x - 512 && unit.position.x < start.x + 512;
    }
    assert!(returned, "patrol reaches the endpoint and returns");
    world.issue_stop(PlayerId(0), galley).unwrap();
    let stopped = world.unit(galley).unwrap().position;
    advance(&mut world, 200);
    assert_eq!(world.unit(galley).unwrap().position, stopped);
}

#[test]
fn naval_hits_include_demolition_damage() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let attacker = ship(&mut world, UnitKind::DemolitionShip, water, 0);
    let victim = ship(
        &mut world,
        UnitKind::Galley,
        TileCoord::new(water.x + 1, water.y),
        1,
    );
    let hp = world.unit(victim).unwrap().hp;
    world.issue_attack(PlayerId(0), attacker, victim).unwrap();
    world.advance();
    assert!(world.unit(victim).is_none_or(|u| u.hp < hp));
    assert_eq!(world.counters()["naval_weapon_hits"], 1);
}

#[test]
fn owner_load_charges_the_detonated_ship_only_to_its_owner() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let kind = UnitKind::DemolitionShip;
    let attacker = ship(&mut world, kind, water, 0);
    let target = ship(
        &mut world,
        UnitKind::Galley,
        TileCoord::new(water.x + 1, water.y),
        1,
    );
    let owner = PlayerId(0);
    let cost = world.player_unit_training(owner, kind).unwrap().cost;
    world.issue_attack(owner, attacker, target).unwrap();
    world.advance();
    world.advance();
    assert_eq!(
        world.owner_load(owner).value_lost,
        u64::from(cost.wood + cost.gold)
    );
    assert_eq!(world.owner_load(PlayerId(1)).value_destroyed, 0);
}

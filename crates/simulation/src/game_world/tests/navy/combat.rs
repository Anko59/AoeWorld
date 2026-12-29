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

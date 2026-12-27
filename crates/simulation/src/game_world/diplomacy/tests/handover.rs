use super::{FIRST, SECOND, at, world};
use crate::{BuildingKind, GameWorld, HandoverError, UnitKind};
use aoe_core::{EntityId, PlayerId, TileRect};

fn building(world: &mut GameWorld, kind: BuildingKind, x: i32, y: i32, side: i32) -> EntityId {
    world
        .insert_building(SECOND, kind, TileRect::from_xywh(x, y, side, side), true)
        .unwrap()
}

fn people(world: &GameWorld, player: PlayerId) -> u32 {
    world.player_economy(player).unwrap().population_used
}

/// Two towns of SECOND: the one at (190, 30) and a second one far south.
#[test]
fn a_domain_passes_with_its_buildings_and_villagers_and_no_other() {
    let mut world = world();
    let seat = world.player_building_ids(SECOND)[0];
    let house = building(&mut world, BuildingKind::House, 200, 40, 2);
    let far_town = building(&mut world, BuildingKind::TownCenter, 190, 200, 4);
    let far_house = building(&mut world, BuildingKind::House, 200, 210, 2);
    let near: Vec<_> = (0..3)
        .map(|n| {
            world
                .spawn_kind(SECOND, UnitKind::Villager, at(188 + n, 40))
                .unwrap()
        })
        .collect();
    let far = world
        .spawn_kind(SECOND, UnitKind::Villager, at(188, 205))
        .unwrap();
    let soldier = world.spawn_militia(SECOND, at(190, 42)).unwrap();
    let (first, second) = (people(&world, FIRST), people(&world, SECOND));

    let mut changed = Vec::new();
    let passed = world.transfer_domain(seat, FIRST, &mut changed).unwrap();

    assert_eq!((passed.buildings, passed.people), (2, 3));
    for id in [seat, house] {
        assert_eq!(world.building(id).unwrap().player, FIRST);
    }
    for id in [far_town, far_house] {
        assert_eq!(world.building(id).unwrap().player, SECOND);
    }
    for &id in &near {
        assert_eq!(world.unit(id).unwrap().player, FIRST);
        assert!(changed.contains(&id));
    }
    for id in [far, soldier] {
        assert_eq!(world.unit(id).unwrap().player, SECOND);
    }
    assert_eq!(people(&world, FIRST), first + 3);
    assert_eq!(people(&world, SECOND), second - 3);
}

#[test]
fn a_seated_steward_goes_with_his_town_and_manages_it_for_the_receiver() {
    let mut world = world();
    let seat = world.player_building_ids(SECOND)[0];
    let steward = world
        .spawn_kind(SECOND, UnitKind::Steward, at(188, 34))
        .unwrap();
    assert!(world.shelter_restored(steward, seat, Default::default()));
    assert_eq!(world.economy.steward_homes[&steward].player, SECOND);
    let before = people(&world, SECOND);

    let passed = world.transfer_domain(seat, FIRST, &mut Vec::new()).unwrap();

    assert_eq!(passed.people, 1);
    let home = &world.economy.steward_homes[&steward];
    assert_eq!((home.player, home.town_center), (FIRST, Some(seat)));
    assert!(world.economy.stewards.active.contains(&steward));
    assert_eq!(people(&world, SECOND), before - 1);
}

#[test]
fn only_a_seat_passes_and_only_to_another_realm() {
    let mut world = world();
    let seat = world.player_building_ids(SECOND)[0];
    let house = building(&mut world, BuildingKind::House, 200, 40, 2);
    let mut hand = |id, to| world.transfer_domain(id, to, &mut Vec::new());
    assert_eq!(hand(house, FIRST), Err(HandoverError::NotASeat));
    assert_eq!(hand(seat, SECOND), Err(HandoverError::NoReceiver));
    assert_eq!(hand(seat, PlayerId(9)), Err(HandoverError::NoReceiver));
}

/// A Castle is a seat of its own: it and what lies nearest to it pass alone.
#[test]
fn a_castle_takes_what_is_nearest_to_it_and_leaves_the_town() {
    let mut world = world();
    let town = world.player_building_ids(SECOND)[0];
    let castle = building(&mut world, BuildingKind::Castle, 190, 120, 4);
    let house = building(&mut world, BuildingKind::House, 190, 128, 2);

    let passed = world
        .transfer_domain(castle, FIRST, &mut Vec::new())
        .unwrap();

    assert_eq!(passed.buildings, 2);
    for (id, owner) in [(castle, FIRST), (house, FIRST), (town, SECOND)] {
        assert_eq!(world.building(id).unwrap().player, owner);
    }
}

#[test]
fn barring_a_short_walk_moves_the_boundary_and_never_takes_the_guard() {
    let mut world = world();
    let town = world.player_building_ids(SECOND)[0];
    let castle = building(&mut world, BuildingKind::Castle, 190, 60, 4);
    let worker = world.spawn_villager(SECOND, at(192, 41)).unwrap();
    let soldier = world.spawn_militia(SECOND, at(189, 62)).unwrap();
    assert!(world.shelter_restored(soldier, castle, Default::default()));
    // The worker is nine tiles from the town and 21 from the Castle.
    // Reaching the town now requires a long detour round the wall.
    for x in 169..214 {
        building(&mut world, BuildingKind::StoneWall, x, 38, 1);
    }
    let mut changed = Vec::new();
    let passed = world.transfer_domain(castle, FIRST, &mut changed).unwrap();
    assert_eq!(passed.people, 1);
    assert_eq!(world.building(town).unwrap().player, SECOND);
    assert_eq!(world.unit(worker).unwrap().player, FIRST);
    assert_eq!(world.unit(soldier).unwrap().player, SECOND);
    assert!(changed.contains(&soldier));
    assert!(world.building(castle).unwrap().garrison.is_empty());
}

#[test]
fn a_capital_cannot_be_given_away_or_pass_with_the_nearest_seat() {
    let mut world = world();
    let town = world.player_building_ids(SECOND)[0];
    let king = world
        .spawn_kind(SECOND, UnitKind::King, at(189, 30))
        .unwrap();
    assert!(world.shelter_restored(king, town, Default::default()));
    assert_eq!(
        world.transfer_domain(town, FIRST, &mut Vec::new()),
        Err(HandoverError::Capital)
    );
    world.issue_ungarrison(SECOND, town, Some(king)).unwrap();
    let palace = building(&mut world, BuildingKind::Wonder, 180, 40, 5);
    assert!(world.shelter_restored(king, palace, Default::default()));
    world.transfer_domain(town, FIRST, &mut Vec::new()).unwrap();
    assert_eq!(world.king(SECOND), Some((king, Some(palace))));
    assert_eq!(world.building(palace).unwrap().player, SECOND);
}

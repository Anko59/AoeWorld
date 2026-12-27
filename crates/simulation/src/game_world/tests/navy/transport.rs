use super::*;

fn fixture() -> (GameWorld, EntityId, EntityId, TileCoord, TileCoord) {
    let mut world = coast();
    let (land, water) = bank(&world);
    let transport = ship(&mut world, UnitKind::TransportShip, water, 0);
    let passenger = world.spawn_militia(PlayerId(0), at(land)).unwrap();
    (world, transport, passenger, land, water)
}

#[test]
fn unit_census_keeps_embarked_soldiers_and_separates_owners() {
    let (mut world, transport, passenger, land, water) = fixture();
    ship(&mut world, UnitKind::Galley, water, 1);
    let before = world.unit_census();
    assert_eq!(before[&PlayerId(0)][UnitKind::Militia as usize], 1);
    assert_eq!(before[&PlayerId(0)][UnitKind::TransportShip as usize], 1);
    assert_eq!(before[&PlayerId(1)][UnitKind::Galley as usize], 1);
    world
        .issue_load(PlayerId(0), &[passenger], transport)
        .unwrap();
    assert!(!world.unit_visible_to(PlayerId(0), passenger));
    let hash = world.canonical_hash();
    assert_eq!(world.unit_census(), before);
    assert_eq!(world.canonical_hash(), hash);
    world.issue_unload(PlayerId(0), transport, land).unwrap();
    assert_eq!(world.unit_census(), before);
}

#[test]
fn load_validates_the_whole_group_ownership_and_kind_atomically() {
    let (mut world, transport, passenger, land, water) = fixture();
    let enemy = world.spawn_villager(PlayerId(1), at(land)).unwrap();
    let fishing = ship(&mut world, UnitKind::FishingShip, water, 0);
    // Distance is a rendezvous order, covered by the crossing journey tests.
    for group in [
        vec![passenger, enemy],
        vec![passenger, fishing],
        vec![passenger, EntityId(999_999)],
        vec![passenger, passenger],
        vec![],
    ] {
        let before = world.canonical_hash();
        assert!(world.issue_load(PlayerId(0), &group, transport).is_err());
        assert_eq!(world.canonical_hash(), before, "invalid group {group:?}");
    }
    assert_eq!(
        world.issue_load(PlayerId(1), &[enemy], transport),
        Err(EconomyError::NotOwner)
    );
    assert!(world.transport_cargo(transport).is_empty());
}

#[test]
fn unload_rejects_other_players_water_and_distant_banks_without_losing_cargo() {
    let (mut world, transport, passenger, land, water) = fixture();
    world
        .issue_load(PlayerId(0), &[passenger], transport)
        .unwrap();
    assert_eq!(
        world.issue_unload(PlayerId(1), transport, land),
        Err(EconomyError::NotOwner)
    );
    for target in [water, TileCoord::new(land.x - 12, land.y)] {
        let before = world.canonical_hash();
        assert!(world.issue_unload(PlayerId(0), transport, target).is_err());
        assert_eq!(world.canonical_hash(), before);
        assert_eq!(world.transport_cargo(transport), &[passenger]);
    }
}

#[test]
fn sinking_a_transport_kills_its_passengers_and_clears_cargo() {
    let (mut world, transport, passenger, _, _) = fixture();
    world
        .issue_load(PlayerId(0), &[passenger], transport)
        .unwrap();
    world.kill_unit(world.lookup[&transport]);
    assert_eq!(world.unit(passenger).unwrap().hp, 0);
    assert_eq!(
        world.unit(passenger).unwrap().death_tick,
        Some(world.tick())
    );
    assert!(world.transport_cargo(transport).is_empty());
    assert!(
        world
            .issue_unload(PlayerId(0), transport, TileCoord::new(1, 1))
            .is_err()
    );
}

#[test]
fn wildlife_clears_a_passenger_target_after_boarding_and_cannot_damage_cargo() {
    use crate::AnimalKind;
    for kind in [AnimalKind::Wolf, AnimalKind::Boar] {
        let mut world = coast();
        let (land, water) = bank(&world);
        let transport = ship(&mut world, UnitKind::TransportShip, water, 0);
        let passenger = world.spawn_villager(PlayerId(0), at(land)).unwrap();
        let animal = world.spawn_animal(kind, at(land)).unwrap();
        if kind == AnimalKind::Boar {
            world.issue_hunt(PlayerId(0), &[passenger], animal).unwrap();
            // A Boar turns on its hunter when the arrow lands.
            let whole = world.animal(animal).unwrap().hp;
            while world.animal(animal).unwrap().hp == whole {
                assert!(world.tick().0 < 60, "no arrow landed");
                world.advance();
            }
        }
        world.advance();
        assert_eq!(
            world.animal(animal).unwrap().target,
            Some(passenger),
            "{kind:?} acquires the passenger before boarding"
        );
        world
            .issue_load(PlayerId(0), &[passenger], transport)
            .unwrap();
        let before = world.unit(passenger).unwrap();
        assert!(before.hp > 0);
        world.advance();
        assert_eq!(world.animal(animal).unwrap().target, None, "{kind:?}");
        advance(&mut world, 60);
        let after = world.unit(passenger).unwrap();
        assert_eq!(
            (after.hp, after.last_hit),
            (before.hp, before.last_hit),
            "{kind:?}"
        );
        assert_eq!(world.transport_cargo(transport), &[passenger]);
    }
}

#[test]
fn training_can_spawn_on_an_embarked_passengers_vacated_bank_tile() {
    use crate::BuildingKind;
    let (mut world, transport, passenger, land, _) = fixture();
    let footprint = TileRect::from_xywh(land.x - 4, land.y - 2, 4, 4);
    let center = world
        .insert_building(PlayerId(0), BuildingKind::TownCenter, footprint, true)
        .unwrap();
    let player = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    player.stockpile.food = 100;
    player.population_cap = 10;
    // A deterministic occupied-perimeter fixture leaves exactly the bank tile
    // available. Embarking must release it for ordinary producer placement.
    for tile in crate::game_world::economy::placement::perimeter(footprint) {
        if tile != land {
            world.economy.blocked_tiles.insert(tile);
        }
    }
    assert!(world.tile_passable(land));
    world
        .issue_load(PlayerId(0), &[passenger], transport)
        .unwrap();
    let population = world.player_economy(PlayerId(0)).unwrap().population_used;
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 25 * 20);
    assert!(world.building(center).unwrap().production_queue.is_empty());
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_used,
        population + 1
    );
    let trained = world
        .units()
        .find(|unit| unit.kind == UnitKind::Villager)
        .unwrap();
    assert_eq!(trained.position, at(land));
    assert_eq!(world.transport_cargo(transport), &[passenger]);
}

#[test]
fn sinking_records_cargo_without_revealing_the_manifest_to_the_attacker() {
    let (mut w, transport, passenger, _, water) = fixture();
    let owner = PlayerId(0);
    let enemy = PlayerId(1);
    let galley = ship(&mut w, UnitKind::Galley, water, 1);
    w.set_fog_disabled(true);
    w.start_match_statistics(None);
    w.issue_load(owner, &[passenger], transport).unwrap();
    let loaded = w.take_match_statistics();
    assert_eq!(loaded.realms[0].composition, [1, 0, 0, 0, 0]);
    let cost = GameWorld::unit_training(UnitKind::Militia).unwrap().cost;
    assert_eq!(
        loaded.realms[0].army_cost,
        [cost.food, cost.wood, cost.gold, cost.stone].map(u64::from)
    );
    w.resolve_hit(
        (galley, enemy),
        transport,
        10_000,
        0,
        crate::DamageKind::Pierce,
        &mut Vec::new(),
    );
    let stats = w.take_match_statistics();
    assert_eq!(stats.realms[0].losses, 2);
    assert_eq!(stats.realms[0].cargo_losses, 1);
    let value = [UnitKind::TransportShip, UnitKind::Militia]
        .into_iter()
        .map(|kind| {
            let c = w.player_unit_training(owner, kind).unwrap().cost;
            u64::from(c.food + c.wood + c.gold + c.stone)
        })
        .sum::<u64>();
    assert_eq!(w.owner_load(owner).value_lost, value);
    assert_eq!(w.owner_load(enemy).value_destroyed, value);
    assert_eq!(stats.realms[1].kills, 2);
    assert_eq!(stats.realms[1].reportable_kills, 1);
    assert_eq!(stats.pairs.iter().map(|p| p.kills).sum::<u64>(), 2);
    let cargo = stats.pairs.iter().find(|p| p.cargo == 1).unwrap();
    assert!(cargo.incoming_visible);
    assert!(!cargo.outgoing_visible);
}

#[test]
fn boarding_in_waves_counts_one_load_and_only_actual_disembarkations() {
    let (mut world, transport, first, land, water) = fixture();
    let me = PlayerId(0);
    let second = world.spawn_villager(me, at(land)).unwrap();
    world.issue_load(me, &[first], transport).unwrap();
    world.issue_load(me, &[second], transport).unwrap();
    assert!(world.issue_unload(me, transport, water).is_err());
    let aboard = world.counters();
    assert_eq!(aboard["transports_loaded"], 1);
    assert_eq!(aboard["units_landed"], 0);
    world.issue_unload(me, transport, land).unwrap();
    world.issue_unload(me, transport, land).unwrap();
    let landed = world.counters();
    assert_eq!(landed["units_landed"], 2);
    assert_eq!(landed["villagers_landed"], 1);
    assert_eq!(landed["soldiers_landed"], 1);
    assert_eq!(landed["settlements_founded_overseas"], 0);
    world.issue_load(me, &[first], transport).unwrap();
    assert_eq!(world.counters()["transports_loaded"], 2);
}

#[test]
fn a_new_town_along_the_same_bank_is_not_an_overseas_settlement() {
    let (mut world, x, _, y) = GameWorld::landing_fixture();
    let west = TileCoord::new(x, y);
    let water = TileCoord::new(x + 1, y);
    let me = PlayerId(0);
    world.set_fog_disabled(true);
    let boat = ship(&mut world, UnitKind::TransportShip, water, 0);
    let builder = world.spawn_villager(me, at(west)).unwrap();
    world.issue_load(me, &[builder], boat).unwrap();
    let bank = TileCoord::new(west.x, west.y + 1);
    world.issue_unload(me, boat, bank).unwrap();
    let town = world
        .issue_build(
            me,
            &[builder],
            BuildingKind::TownCenter,
            TileCoord::new(west.x - 8, west.y),
            false,
        )
        .unwrap();
    for _ in 0..6000 {
        world.advance();
        if world.building(town).unwrap().is_complete() {
            break;
        }
    }
    assert!(world.building(town).unwrap().is_complete());
    assert_eq!(world.counters()["units_landed"], 1);
    assert_eq!(world.counters()["settlements_founded_overseas"], 0);
}

#[test]
fn converting_a_transport_strands_no_passenger_aboard_a_ship_that_is_gone() {
    let (mut world, transport, passenger, _, _) = fixture();
    world
        .issue_load(PlayerId(0), &[passenger], transport)
        .unwrap();
    assert!(world.convert_unit(transport, PlayerId(1), &mut Vec::new()));
    assert!(
        world.unit(transport).is_none(),
        "the ship has a new identity"
    );
    assert!(
        world.transport_cargo(transport).is_empty(),
        "nobody is left aboard the old one"
    );
    let stranded = world.unit(passenger).is_some_and(|u| u.hp > 0)
        && world
            .economy
            .embarked
            .get(&passenger)
            .is_some_and(|ship| world.unit(*ship).is_none());
    assert!(
        !stranded,
        "a living passenger rides a ship that does not exist"
    );
}

#[test]
fn the_king_aboard_cannot_be_deleted_and_the_ships_killer_wins() {
    let (owner, enemy) = (PlayerId(0), PlayerId(1));
    let mut game = coast();
    let home = game
        .place_town_center(owner, TileCoord::new(10, 10))
        .unwrap();
    game.place_town_center(enemy, TileCoord::new(10, 30))
        .unwrap();
    let (land, water) = bank(&game);
    let transport = ship(&mut game, UnitKind::TransportShip, water, 0);
    let king = game.spawn_kind(owner, UnitKind::King, at(land)).unwrap();
    game.issue_load(owner, &[king], transport).unwrap();
    assert!(game.issue_delete(owner, &[transport]).is_err());
    assert_eq!(game.transport_cargo(transport), &[king]);
    let attacker = ship(
        &mut game,
        UnitKind::Galley,
        TileCoord::new(water.x + 2, water.y),
        1,
    );
    let saved = game.snapshot([0; 32]).unwrap();
    game.resolve_hit(
        (attacker, enemy),
        transport,
        10000,
        0,
        crate::DamageKind::Pierce,
        &mut Vec::new(),
    );
    game.advance();
    assert_eq!(game.surrendered_to(owner), Some(enemy));
    let event = game
        .conquest_events()
        .iter()
        .find(|e| e.kind == aoe_core::ConquestKind::KingKilled)
        .unwrap();
    assert_eq!((event.entity, event.attacker), (king, Some(attacker)));

    let mut at_sea = coast();
    at_sea.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    assert_eq!(at_sea.transport_cargo(transport), &[king]);
    at_sea.tick.0 += 180 * u64::from(at_sea.config.tick_hz);
    assert!(at_sea.king_in_exile(owner));
    at_sea.resolve_hit(
        (attacker, enemy),
        home,
        10000,
        0,
        crate::DamageKind::Pierce,
        &mut Vec::new(),
    );
    at_sea.advance();
    assert_eq!(at_sea.surrendered_to(owner), Some(enemy));
    assert_eq!(at_sea.unit(transport).unwrap().player, enemy);
    assert!(at_sea.transport_cargo(transport).is_empty());
    assert_eq!(at_sea.unit(king).unwrap().hp, 0);
}

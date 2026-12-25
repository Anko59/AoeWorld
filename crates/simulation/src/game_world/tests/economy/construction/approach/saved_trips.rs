//! A villager nobody watches stands at its start until its landing tick
//! (`route_scheduler/order/commute.rs`): a loaded game keeps that appointment.
use super::*;
use crate::game_world::tests::snapshot_roundtrip::{flat, roundtrip};

/// The hash of each part of the world, up to that part alone.
fn parts(world: &GameWorld) -> Vec<(&'static str, [u8; 32])> {
    let mut parts = Vec::new();
    world.canonical_hash_with_checkpoints(|part, hash| parts.push((part, hash)));
    parts
}

fn differs(one: &GameWorld, other: &GameWorld) -> Option<&'static str> {
    let (a, b) = (parts(one), parts(other));
    assert_eq!(a.len(), b.len());
    a.iter().zip(&b).find(|(a, b)| a != b).map(|(a, _)| a.0)
}

/// A builder and an idle villager, both on their way with nobody watching.
fn two_trips() -> (GameWorld, [EntityId; 2]) {
    let (mut w, _, _) = village();
    w.set_human_seats(&[PlayerId(1)]);
    let builder = villager_at(&mut w, 90, 100);
    let mover = villager_at(&mut w, 90, 110);
    fixture::survey(&mut w, PlayerId(0), at(100, 100), 6);
    w.issue_build(
        PlayerId(0),
        &[builder],
        BuildingKind::House,
        at(100, 100),
        false,
    )
    .unwrap();
    let to = WorldPosition::from_tile_center(at(104, 112)).unwrap();
    w.issue_trip_move(mover, to).unwrap();
    (w, [builder, mover])
}

fn load(saved: &GameWorld) -> GameWorld {
    let mut fresh = world();
    fresh.set_human_seats(&[PlayerId(1)]);
    let (loaded, report) = roundtrip(saved, fresh);
    assert_eq!(report.units_lost + report.jobs_lost, 0);
    loaded
}

/// Plays both worlds side by side: the same bodies and the same work each tick.
fn play_alike(one: &mut GameWorld, other: &mut GameWorld, ticks: u32) {
    for _ in 0..ticks {
        one.advance();
        other.advance();
        for (a, b) in one.units().zip(other.units()) {
            assert_eq!(
                (a.id, a.position),
                (b.id, b.position),
                "tick {}",
                one.tick.0
            );
        }
        for (a, b) in one.buildings().zip(other.buildings()) {
            assert_eq!(
                (a.id, a.work_done),
                (b.id, b.work_done),
                "tick {}",
                one.tick.0
            );
        }
    }
}

#[test]
fn a_loaded_game_keeps_the_trips_nobody_watches() {
    for played in [1, 20, 60, 150] {
        let (mut played_on, ids) = two_trips();
        advance(&mut played_on, played);
        let mut loaded = load(&played_on);
        for id in ids {
            let trip = played_on.economy.commuting.get(&id);
            assert!(trip.is_some());
            assert_eq!(
                loaded.economy.commuting.get(&id),
                trip,
                "saved after {played}"
            );
        }
        assert_eq!(differs(&played_on, &loaded), None, "loaded after {played}");
        play_alike(&mut played_on, &mut loaded, 600);
        assert_eq!(loaded.route_metrics.commute_arrivals, 2);
        assert_eq!(
            differs(&played_on, &loaded),
            None,
            "played on after {played}"
        );
    }
}

/// A trip that ends early leaves the walker as far as it would have come
/// since it set out, not since the load.
#[test]
fn a_loaded_villager_whose_trip_ends_early_keeps_the_way_walked() {
    let (mut played_on, ids) = two_trips();
    advance(&mut played_on, 80);
    let mut loaded = load(&played_on);
    play_alike(&mut played_on, &mut loaded, 40);
    let back = WorldPosition::from_tile_center(at(85, 100)).unwrap();
    for id in ids {
        let start = played_on.unit(id).unwrap().position;
        for world in [&mut played_on, &mut loaded] {
            assert!(world.economy.commuting.contains_key(&id));
            world.issue_move(id, back).unwrap();
        }
        let from = |world: &GameWorld| world.movement_order(id).unwrap().origin;
        assert_ne!(from(&played_on), start, "it had walked");
        assert_eq!(from(&loaded), from(&played_on));
    }
    play_alike(&mut played_on, &mut loaded, 200);
}

/// With no finished drop-off the gatherer cannot bank loads where it stands
/// (`office_approach`), so it makes the trip.
#[test]
fn a_loaded_gatherer_keeps_its_trip_to_work() {
    let (mut played_on, wood, _) = resource_world(ResourceKind::Wood);
    played_on.set_human_seats(&[PlayerId(1)]);
    let id = (18..40)
        .map(|x| WorldPosition::from_tile_center(at(wood.tile.x + x, wood.tile.y)).unwrap())
        .find_map(|from| played_on.spawn_villager(PlayerId(0), from).ok())
        .unwrap();
    played_on.issue_gather(PlayerId(0), id, wood.id).unwrap();
    let trip = played_on.economy.commuting[&id];
    advance(&mut played_on, 30);
    assert_eq!(played_on.economy.commuting.get(&id), Some(&trip));
    let mut fresh = flat().0;
    fresh.set_human_seats(&[PlayerId(1)]);
    let (loaded, _) = roundtrip(&played_on, fresh);
    assert_eq!(loaded.economy.commuting.get(&id), Some(&trip));
}

/// The source runs out while a load is on its way home: the loaded game can
/// no longer give the gatherer its job, only the way home.
#[test]
fn a_loaded_villager_keeps_its_trip_home_from_an_exhausted_tree() {
    let (mut played_on, wood, _) = resource_world(ResourceKind::Wood);
    let near =
        |x, y| WorldPosition::from_tile_center(at(wood.tile.x + x, wood.tile.y + y)).unwrap();
    (18..40)
        .find_map(|x| {
            played_on
                .place_town_center(PlayerId(0), at(wood.tile.x + x, wood.tile.y))
                .ok()
        })
        .unwrap();
    let id = (2..6)
        .find_map(|y| played_on.spawn_villager(PlayerId(0), near(0, y)).ok())
        .unwrap();
    let load = crate::CarriedResource {
        kind: ResourceKind::Wood,
        amount: 10,
    };
    let index = played_on.lookup[&id];
    played_on.units[index].state.carried = Some(load);
    played_on.set_human_seats(&[PlayerId(1)]);
    // It walks its load home instead of banking it where it stands.
    played_on.economy.no_sleep = true;
    played_on.issue_gather(PlayerId(0), id, wood.id).unwrap();
    let trip = played_on.economy.commuting[&id];
    let left = played_on.resource_remaining(wood.id).unwrap();
    played_on.deplete_resource(wood.id, left).unwrap();
    advance(&mut played_on, 30);
    assert_eq!(played_on.economy.commuting.get(&id), Some(&trip));
    let mut fresh = flat().0;
    fresh.set_human_seats(&[PlayerId(1)]);
    let (loaded, report) = roundtrip(&played_on, fresh);
    assert_eq!(report.jobs_lost, 1, "the tree is gone");
    assert_eq!(loaded.unit(id).unwrap().carried, Some(load));
    assert_eq!(loaded.economy.commuting.get(&id), Some(&trip));
}

#[test]
fn a_saved_trip_lands_at_the_same_time_at_another_tick_rate() {
    let (mut saved, ids) = two_trips();
    advance(&mut saved, 40);
    let mut fresh = world();
    fresh.set_human_seats(&[PlayerId(1)]);
    fresh.set_tick_hz(saved.config.tick_hz * 2);
    let (loaded, _) = roundtrip(&saved, fresh);
    for id in ids {
        let (due, to) = saved.economy.commuting[&id];
        assert_eq!(loaded.economy.commuting[&id], (due * 2, to));
    }
}

#[test]
fn a_damaged_landing_tick_cannot_hold_a_villager() {
    let (saved, ids) = two_trips();
    for trip in [(0, 0), (u64::MAX, u64::MAX), (u64::MAX, 0)] {
        let mut snapshot = saved.snapshot([0; 32]).unwrap();
        for record in &mut snapshot.units {
            record.trip = record.trip.map(|_| trip);
        }
        let mut loaded = world();
        loaded.set_human_seats(&[PlayerId(1)]);
        loaded
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        for id in ids {
            let left = loaded.economy.commuting[&id].0 - loaded.tick.0;
            assert!((1..=30_000).contains(&left), "{left}");
            let away = at(85, 100);
            let away = WorldPosition::from_tile_center(away).unwrap();
            loaded.issue_move(id, away).unwrap();
        }
    }
}

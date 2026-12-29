//! A villager nobody watches stands at its start until its landing tick
//! (`route_scheduler/order/commute.rs`): a loaded game keeps that appointment.
use super::*;
use crate::game_world::tests::snapshot_roundtrip::{flat, roundtrip};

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

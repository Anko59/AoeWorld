//! A loaded save builds each player's Steward zones on that player's own
//! second, and a Steward does not act before its zone exists.
use super::*;
use crate::game_world::tests::far_orders::{center, wide_world};
use aoe_core::{Formation, TileRect};

#[test]
fn restored_steward_zones_wait_for_their_players_second() {
    let (mut saved, start) = flat();
    let player = PlayerId(0);
    saved.initialize_village(player, start).unwrap();
    let at = saved.units().next().unwrap().position;
    let steward = saved
        .spawn_kind(player, crate::UnitKind::Steward, at)
        .unwrap();
    let center = saved.buildings().next().unwrap().id;
    saved.issue_garrison(player, steward, center).unwrap();
    for _ in 0..40 {
        saved.advance();
    }
    let (mut restored, _) = roundtrip(&saved, flat().0);
    let hz = u64::from(restored.config.tick_hz);
    let (mut built, mut seen) = (None, false);
    for _ in 0..(12 * hz) {
        restored.advance();
        let waiting = restored.steward_zone_pending(player);
        seen |= waiting;
        if seen && built.is_none() && !waiting {
            built = Some(restored.tick.0);
        }
    }
    let built = built.expect("the zone is built within the stagger");
    assert_eq!((built / hz) % 8, 0, "player 0 looks on its own second");
}

/// The land of a person who plays is worked out while the game loads; an AI
/// realm still waits for its own second.
#[test]
fn a_players_own_zone_is_there_before_the_first_tick() {
    let (mut saved, start) = flat();
    let player = PlayerId(0);
    saved.initialize_village(player, start).unwrap();
    let at = saved.units().next().unwrap().position;
    let steward = saved
        .spawn_kind(player, crate::UnitKind::Steward, at)
        .unwrap();
    let center = saved.buildings().next().unwrap().id;
    saved.issue_garrison(player, steward, center).unwrap();
    for _ in 0..40 {
        saved.advance();
    }
    let load = |seat| {
        let mut fresh = flat().0;
        fresh.set_human_seats(&[seat]);
        roundtrip(&saved, fresh).0
    };
    assert!(!load(player).steward_zone_pending(player));
    assert!(load(PlayerId(1)).steward_zone_pending(player));
}

#[test]
fn a_restored_mover_keeps_its_route() {
    let mut saved = wide_world();
    let player = PlayerId(0);
    let origin = center(40, 20);
    let mover = saved.spawn_unit(player, origin).unwrap();
    let soldiers = [center(40, 39), center(40, 41)].map(|at| {
        saved
            .spawn_kind(player, crate::UnitKind::Militia, at)
            .unwrap()
    });
    for row in [20, 40] {
        saved
            .insert_building(
                player,
                crate::BuildingKind::House,
                TileRect::from_xywh(54, row - 3, 2, 7),
                true,
            )
            .unwrap();
    }
    assert!(saved.issue_move(mover, center(75, 20)).unwrap());
    saved
        .issue_formation_move(
            player,
            &soldiers,
            Formation::Line,
            center(75, 40),
            false,
            false,
        )
        .unwrap();
    for _ in 0..12 {
        saved.advance();
    }

    let leader = soldiers[0];
    assert!(!saved.formation_member_probe(leader).unwrap().0);
    assert_ne!(saved.unit(mover).unwrap().position, origin);
    assert_ne!(saved.unit(leader).unwrap().position, center(40, 39));
    let checkpoint = |world: &GameWorld, id, ahead| {
        world
            .movement_checkpoint(id, ahead)
            .map(|(at, _)| at.tile_floor())
    };
    let detours = [mover, leader].map(|id| checkpoint(&saved, id, 16 * 1024));
    for (detour, row) in detours.into_iter().zip([20, 40]) {
        assert_ne!(detour.expect("committed route through the detour").y, row);
    }

    let (mut restored, _) = roundtrip(&saved, wide_world());
    assert_eq!(
        [mover, leader].map(|id| checkpoint(&restored, id, 16 * 1024)),
        detours,
        "both committed detours survive the load"
    );
    restored.advance();
    assert_eq!(restored.route_metrics.route_work_restored, 0);
    for id in [mover, leader] {
        assert_ne!(
            restored.unit(id).unwrap().position,
            saved.unit(id).unwrap().position
        );
        assert_eq!(
            checkpoint(&restored, id, 64 * 1024),
            checkpoint(&saved, id, 64 * 1024)
        );
    }
}

/// A mover saved while it searches its next leg keeps the legs it already
/// committed; only the search past their end starts again (#1849).
#[test]
fn a_restored_searching_mover_keeps_its_committed_legs() {
    let mut saved = wide_world();
    let mover = saved.spawn_unit(PlayerId(0), center(40, 20)).unwrap();
    saved
        .insert_building(
            PlayerId(0),
            crate::BuildingKind::House,
            TileRect::from_xywh(54, 17, 2, 7),
            true,
        )
        .unwrap();
    assert!(saved.issue_move(mover, center(75, 20)).unwrap());
    for _ in 0..12 {
        saved.advance();
    }
    let checkpoint = |world: &GameWorld| {
        world
            .movement_checkpoint(mover, 16 * 1024)
            .map(|(at, _)| at.tile_floor())
    };
    let detour = checkpoint(&saved).expect("committed route through the detour");
    let index = saved.lookup[&mover];
    assert!(!saved.units[index].route.is_empty());
    saved.units[index].state.planning = true;

    let (restored, _) = roundtrip(&saved, wide_world());
    assert_eq!(
        checkpoint(&restored),
        Some(detour),
        "the committed legs survive the load"
    );
    assert!(
        matches!(
            restored.units[restored.lookup[&mover]].route_work_kind,
            crate::game_world::route_scheduler::RouteWorkKind::Other
        ),
        "the saved legs were used, not searched again"
    );
}

/// A group that has arrived is loaded as arrived: its leader gets no order
/// and no search (14,318 such groups on asia14 searched again on load).
#[test]
fn a_restored_arrived_group_does_not_search_again() {
    let mut saved = wide_world();
    let player = PlayerId(0);
    let soldiers = [center(40, 39), center(40, 41)].map(|at| {
        saved
            .spawn_kind(player, crate::UnitKind::Militia, at)
            .unwrap()
    });
    saved
        .issue_formation_move(
            player,
            &soldiers,
            Formation::Line,
            center(48, 40),
            false,
            false,
        )
        .unwrap();
    for _ in 0..200 {
        saved.advance();
    }
    let leader = soldiers[0];
    assert!(
        saved.units[saved.lookup[&leader]].order.is_none(),
        "the group arrived"
    );
    let at = soldiers.map(|id| saved.unit(id).unwrap().position);

    let (mut restored, _) = roundtrip(&saved, wide_world());
    restored.advance();
    assert!(
        restored.units[restored.lookup[&leader]].order.is_none(),
        "an arrived group is loaded without an order"
    );
    assert_eq!(restored.route_metrics.route_work_restored, 0);
    assert_eq!(soldiers.map(|id| restored.unit(id).unwrap().position), at);
}

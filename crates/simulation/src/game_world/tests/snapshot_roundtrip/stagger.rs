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

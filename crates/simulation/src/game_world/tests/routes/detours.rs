//! Short straight-line orders can need country-scale detours. Search work
//! limits are scheduling boundaries, never evidence that a goal is sealed.
use super::super::far_orders::{center, wide_world};
use super::*;
use crate::{Terrain, UnitKind};
use aoe_map::{ResourceKind, ResourceNode};

fn forest(world: &mut GameWorld, tiles: impl Iterator<Item = TileCoord>) {
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        panic!("map fixture")
    };
    for tile in tiles {
        overlay
            .insert_starting_resource(
                generator,
                ResourceNode::starting(tile, ResourceKind::Wood).unwrap(),
            )
            .unwrap();
    }
    world.prepare_navigation(&|| false).unwrap();
}

fn arrive(world: &mut GameWorld, origin: TileCoord, destination: TileCoord) -> Vec<TileCoord> {
    let id = world
        .spawn_kind(PlayerId(0), UnitKind::Scout, center(origin.x, origin.y))
        .unwrap();
    world
        .issue_move(id, center(destination.x, destination.y))
        .unwrap();
    let mut visited = vec![origin];
    let mut started = false;
    let mut pause = 0;
    let mut previous_position = world.unit(id).unwrap().position;
    for _ in 0..40_000 {
        let before = world.route_metrics.clone();
        world.advance();
        // One unit: at most its one fast attempt and its two slices a tick.
        assert!(
            world.route_metrics.issue_work - before.issue_work
                <= u64::from(crate::game_movement::FAST_ROUTE_WORK)
        );
        assert!(
            world.route_metrics.fair_work + world.route_metrics.lookahead_work
                - before.fair_work
                - before.lookahead_work
                <= 2 * u64::from(crate::game_world::route_scheduler::ROUTE_SLICE_WORK)
        );
        assert_eq!(
            world.movement_failure(id),
            None,
            "stopped before arrival: {:?}",
            world.unit(id)
        );
        let tile = world.unit(id).unwrap().position.tile_floor();
        let position = world.unit(id).unwrap().position;
        started |= position != previous_position;
        pause = if position == previous_position {
            pause + 1
        } else {
            0
        };
        assert!(
            !started || pause <= 20,
            "the moving order paused mid-detour at {tile:?}"
        );
        previous_position = position;
        if visited.last() != Some(&tile) {
            visited.push(tile);
        }
        if world.movement_order(id).is_none() {
            break;
        }
    }
    assert_eq!(
        world.unit(id).unwrap().position,
        center(destination.x, destination.y)
    );
    assert_eq!(world.route_scheduler_stats().waiting_units, 0);
    visited
}

#[test]
fn near_and_far_orders_cross_a_long_forest_wall_at_its_distant_gap() {
    for (from, to) in [(510, 514), (462, 562)] {
        let mut world = wide_world();
        forest(
            &mut world,
            (0..4_096)
                .filter(|y| *y != 64)
                .map(|y| TileCoord::new(512, y)),
        );
        let visited = arrive(
            &mut world,
            TileCoord::new(from, 400),
            TileCoord::new(to, 400),
        );
        assert!(visited.contains(&TileCoord::new(512, 64)));
    }
}

/// World12: an AI ordered its army over the sea again and again. The army
/// stood on the nearest shore, and formed up anew for each order.
#[test]
fn an_unseen_army_on_the_nearest_shore_stands_still_when_ordered_over_the_water_again() {
    let mut world = wide_world();
    let Terrain::Map { generator, .. } = &world.terrain else {
        panic!("map fixture")
    };
    let side = 4_096 / aoe_map::CHUNK_TILES;
    let chunks = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .map(|(x, y)| generator.prepare_static_navigation_chunk(x, y, &|| false))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    generator.install_static_navigation(chunks).unwrap();
    world.set_human_seats(&[PlayerId(2)]);
    forest(&mut world, (0..4_096).map(|y| TileCoord::new(512, y)));
    let ids = (0..12)
        .map(|n| {
            let at = center(440 + n % 4, 200 + n / 4);
            world.spawn_kind(PlayerId(0), UnitKind::Knight, at).unwrap()
        })
        .collect::<Vec<_>>();
    let order = |world: &mut GameWorld, goal| {
        let line = aoe_core::Formation::Line;
        world
            .issue_formation_move(PlayerId(0), &ids, line, goal, false, true)
            .unwrap();
    };
    order(&mut world, center(700, 230));
    let walks = |world: &GameWorld| ids.iter().any(|&id| world.unit(id).unwrap().moving);
    for _ in 0..4_000 {
        world.advance();
        if !walks(&world) {
            break;
        }
    }
    assert!(!walks(&world));
    let places = |world: &GameWorld| {
        let at = ids.iter().map(|&id| world.unit(id).unwrap().position);
        at.collect::<Vec<_>>()
    };
    let shore = places(&world);
    assert!(shore.iter().all(|p| (490..512).contains(&p.tile_floor().x)));
    for goal in [center(700, 230), center(720, 234)] {
        order(&mut world, goal);
        for _ in 0..200 {
            world.advance();
            assert_eq!(places(&world), shore);
        }
    }
    assert_eq!(world.route_metrics.kept_at_shore, 24);
    // Ground it can reach is an order like any other.
    order(&mut world, center(440, 300));
    for _ in 0..4_000 {
        world.advance();
    }
    assert!(places(&world).iter().all(|p| p.tile_floor().x < 470));
}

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
fn a_near_order_crosses_a_long_forest_wall_at_its_distant_gap() {
    let mut world = wide_world();
    forest(
        &mut world,
        (0..4_096)
            .filter(|y| *y != 64)
            .map(|y| TileCoord::new(512, y)),
    );
    let visited = arrive(
        &mut world,
        TileCoord::new(510, 400),
        TileCoord::new(514, 400),
    );
    assert!(visited.contains(&TileCoord::new(512, 64)));
}

#[test]
fn a_far_order_crosses_a_long_forest_wall_at_its_distant_gap() {
    let mut world = wide_world();
    forest(
        &mut world,
        (0..4_096)
            .filter(|y| *y != 64)
            .map(|y| TileCoord::new(512, y)),
    );
    let visited = arrive(
        &mut world,
        TileCoord::new(462, 400),
        TileCoord::new(562, 400),
    );
    assert!(visited.contains(&TileCoord::new(512, 64)));
}

#[test]
fn a_sealed_forest_destination_is_approached_to_the_nearest_reachable_tile() {
    let mut world = wide_world();
    let ring = (510..=514).flat_map(|y| {
        (510..=514).filter_map(move |x| {
            (x == 510 || x == 514 || y == 510 || y == 514).then_some(TileCoord::new(x, y))
        })
    });
    forest(&mut world, ring);
    let id = world.spawn_unit(PlayerId(0), center(508, 512)).unwrap();
    assert_eq!(world.issue_move(id, center(512, 512)), Ok(true));
    for _ in 0..1000 {
        world.advance();
        if world.movement_order(id).is_none() {
            break;
        }
    }
    // All four cardinal approaches tie in squared distance; canonical y/x
    // ordering picks the north tile, even though the unit starts west.
    assert_eq!(world.unit(id).unwrap().position, center(512, 509));
    assert_eq!(
        world.movement_failure(id),
        Some(GameWorldError::Unreachable)
    );
    assert_eq!(world.route_scheduler_stats().waiting_units, 0);
}

#[test]
fn route_work_is_counted_by_kind() {
    let player = PlayerId(0);
    let mut saved = wide_world();
    let mover = saved.spawn_villager(player, center(40, 30)).unwrap();
    // The save interrupts the search before it commits a route.
    saved.fast_route_budget = Some(1);
    assert!(saved.issue_move(mover, center(75, 30)).unwrap());
    assert!(saved.route_metrics.route_work_other > 0);
    assert!(saved.waiting_for_route(saved.lookup[&mover]));
    assert_eq!(saved.state_census().wait_p95_requester, Some("single_move"));
    let (mut restored, _) = super::super::snapshot_roundtrip::roundtrip(&saved, wide_world());
    for _ in 0..60 {
        if restored.route_metrics.route_work_restored > 0 {
            break;
        }
        restored.advance();
    }
    assert!(restored.route_metrics.route_work_restored > 0);

    let mut gathering = wide_world();
    let tree = TileCoord::new(41, 30);
    forest(&mut gathering, std::iter::once(tree));
    let node = ResourceNode::starting(tree, ResourceKind::Wood).unwrap();
    gathering
        .place_town_center(player, TileCoord::new(80, 32))
        .unwrap();
    let worker = gathering.spawn_villager(player, center(40, 30)).unwrap();
    gathering.issue_gather(player, worker, node.id).unwrap();
    for _ in 0..120 {
        gathering.advance();
        if gathering.unit(worker).unwrap().task == crate::UnitTask::Gathering {
            break;
        }
    }
    assert_eq!(
        gathering.unit(worker).unwrap().task,
        crate::UnitTask::Gathering
    );
    // Start the return on the next work tick without waiting to harvest the load.
    let index = gathering.lookup[&worker];
    gathering.units[index].state.carried = Some(crate::CarriedResource {
        kind: ResourceKind::Wood,
        amount: 10,
    });
    let trip_before = gathering.route_metrics.route_work_trip;
    for _ in 0..60 {
        gathering.advance();
        if gathering.route_metrics.route_work_trip > trip_before {
            break;
        }
    }
    assert_eq!(
        gathering.unit(worker).unwrap().task,
        crate::UnitTask::Returning
    );
    assert!(gathering.route_metrics.route_work_trip > trip_before);

    let mut march = wide_world();
    let origin = center(40, 30);
    let destination = center(400, 30);
    let marcher = march.spawn_villager(player, origin).unwrap();
    assert!(march.issue_move(marcher, destination).unwrap());
    for _ in 0..60 {
        march.advance();
        if march.route_metrics.route_work_lookahead > 0 {
            break;
        }
    }
    assert_ne!(march.unit(marcher).unwrap().position, origin);
    assert_eq!(
        march.movement_order(marcher).unwrap().destination,
        destination
    );
    let ahead = march.route_metrics.route_work_lookahead;
    assert!(ahead > 0);
    assert_eq!(march.route_metrics.route_work_lookahead_unwalked, 0);

    assert!(march.issue_move(marcher, center(40, 100)).unwrap());
    let discarded = march.route_metrics.route_work_lookahead_unwalked;
    assert!(
        discarded > 0 && discarded <= ahead,
        "discarded {discarded} of {ahead}"
    );
}

#[test]
fn lookahead_books_no_guided_work() {
    let mut march = wide_world();
    let marcher = march.spawn_villager(PlayerId(0), center(40, 30)).unwrap();
    assert!(march.issue_move(marcher, center(400, 30)).unwrap());
    for _ in 0..60 {
        march.advance();
        if march.route_metrics.route_work_lookahead > 0 {
            break;
        }
    }
    // Look-ahead is still counted on a plain march; the guide shadow is gone.
    assert!(march.route_metrics.route_work_lookahead > 0);
    let counters = march.counters();
    assert!(counters.contains_key("route_work_lookahead"));
    assert!(counters.contains_key("route_work_lookahead_unwalked"));
    assert!(!counters.contains_key("route_work_lookahead_guided"));
    assert!(!counters.contains_key("route_guide_descent_steps"));
}

/// An unseen army scouts only its next leg. At a long wall the scout ended
/// nearest the goal, in front of the wall: the army walked there, was led
/// back round, scouted once more and came back to the same tree for ever.
#[test]
fn an_unseen_army_passes_a_long_wall_instead_of_walking_to_and_fro() {
    const GAP: i32 = 700;
    let mut world = wide_world();
    world.set_human_seats(&[PlayerId(2)]);
    forest(
        &mut world,
        (0..4_096)
            .filter(|&y| (y - GAP).abs() > 2)
            .map(|y| TileCoord::new(512, y)),
    );
    let ids = (0..12)
        .map(|n| {
            let at = center(440 + n % 4, 200 + n / 4);
            world.spawn_kind(PlayerId(0), UnitKind::Knight, at).unwrap()
        })
        .collect::<Vec<_>>();
    let goal = center(560, 200);
    world
        .issue_formation_move(
            PlayerId(0),
            &ids,
            aoe_core::Formation::Line,
            goal,
            false,
            true,
        )
        .unwrap();
    let mut walked = 0;
    let mut last = world.unit(ids[0]).unwrap().position;
    let mut dead_end: Option<TileCoord> = None;
    let mut left = false;
    for tick in 0..20_000 {
        world.advance();
        let unit = world.unit(ids[0]).unwrap();
        if tick % 20 == 0 {
            let (x, y) = (unit.position.x - last.x, unit.position.y - last.y);
            walked += i64::from(x.abs().max(y.abs())) / 1024;
            last = unit.position;
        }
        // Once it knows the dead end and has turned back, it stays away.
        let tile = unit.position.tile_floor();
        if world.route_metrics.whole_road_columns > 0 {
            let end = *dead_end.get_or_insert(tile);
            let away = (tile.x - end.x).abs().max((tile.y - end.y).abs());
            left |= away >= 8 && tile.x < 512;
            assert!(
                !left || tile.x > 512 || away >= 4,
                "back at {end:?}, tick {tick}"
            );
        }
        if !unit.moving && unit.position.tile_floor().x > 512 {
            break;
        }
    }
    assert!(
        world.route_metrics.whole_road_columns > 0,
        "no dead end met"
    );
    for id in ids {
        let at = world.unit(id).unwrap().position.tile_floor();
        assert!(
            (at.x - 560).abs() <= 12 && (at.y - 200).abs() <= 12,
            "{id:?} ended at {at:?}"
        );
    }
    // To the wall, down to the gap and back up: one visit to the dead end.
    assert!(walked < 1_500, "walked {walked} tiles");
}

/// World12: thousands of one realm's soldiers, sent to a point across the
/// sea, walked for ever between two points of their own shore, each search
/// naming the other one as the nearest.
#[test]
fn an_unseen_army_halts_where_no_way_leads_nearer_its_goal() {
    let mut world = wide_world();
    world.set_human_seats(&[PlayerId(2)]);
    forest(&mut world, (0..4_096).map(|y| TileCoord::new(512, y)));
    let ids = (0..12)
        .map(|n| {
            let at = center(440 + n % 4, 200 + n / 4);
            world.spawn_kind(PlayerId(0), UnitKind::Knight, at).unwrap()
        })
        .collect::<Vec<_>>();
    let line = aoe_core::Formation::Line;
    // The same order again must not set the walk off anew.
    for _ in 0..3 {
        world
            .issue_formation_move(PlayerId(0), &ids, line, center(700, 230), false, true)
            .unwrap();
        for _ in 0..4_000 {
            world.advance();
        }
        let before: Vec<_> = ids.iter().map(|&id| world.unit(id).unwrap()).collect();
        for _ in 0..1_000 {
            world.advance();
        }
        for unit in before {
            let now = world.unit(unit.id).unwrap();
            assert!(!now.moving, "{unit:?} walks on");
            assert_eq!(now.position, unit.position);
            assert!((500..512).contains(&now.position.tile_floor().x), "{now:?}");
        }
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

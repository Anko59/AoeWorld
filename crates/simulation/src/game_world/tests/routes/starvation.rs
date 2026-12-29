//! The owner's frozen match (100 players, 11,000 units): 669 of the human's
//! 874 "Moving" units did not move in five minutes. Two near searches held
//! their player's near slots for hours: orders into sealed ground flooding a
//! continent, restarted from nothing by every building placed on the flood.
//! Everyone behind them was refused a slot, and the fair share was divided by
//! all waiting units (847 of them), so the holders got 1 or 2 work a tick
//! while the rest of the share went unused. Every waiting unit must now get
//! an answer, a route or a failure that ends its order, in bounded time.
use super::fairness::tile_position;
use super::*;

use crate::game_world::route_scheduler::NEAR_ROUTE_ANSWER_TICKS as NEAR_ANSWER_TICKS;

const CX: i32 = 500;
const CY: i32 = 500;
/// Radius of sealed ground too large for the sealed-destination proof, whose
/// centre is still a near route (at most 64 tiles) from just outside it.
const RADIUS: i32 = 40;

fn sealed_near_world() -> GameWorld {
    let config = WorldConfig::new(1_024, 1_024, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    for dx in -RADIUS..=RADIUS {
        for dy in -RADIUS..=RADIUS {
            if dx.abs() == RADIUS || dy.abs() == RADIUS {
                world
                    .economy
                    .blocked_tiles
                    .insert(TileCoord::new(CX + dx, CY + dy));
            }
        }
    }
    // A wall 140 long: going around it costs more than the fast attempt, so
    // each order needs a search slot, yet it has an ordinary near route.
    for x in 130..270 {
        world.economy.blocked_tiles.insert(TileCoord::new(x, 200));
    }
    world
}

#[test]
fn route_refusal_is_shared_by_the_region_pair_until_terrain_changes() {
    let mut world = sealed_near_world();
    let player = PlayerId(3);
    let issue = |world: &mut GameWorld, x, goal_x| {
        let id = world
            .spawn_unit(player, tile_position(x, CY - RADIUS - 1))
            .unwrap();
        world.issue_task_move(id, tile_position(goal_x, CY))
    };
    assert_eq!(issue(&mut world, CX, CX), Err(GameWorldError::Unreachable));
    let first = world.region_stats();
    assert!(first.searched > 0);
    assert_eq!(first.frontier_cells, 0);
    for offset in 1..5 {
        assert_eq!(
            issue(&mut world, CX + offset, CX + offset),
            Err(GameWorldError::Unreachable)
        );
    }
    assert_eq!(world.region_stats().searched, first.searched);
    assert_eq!(world.region_stats().frontier_cells, first.frontier_cells);
    assert_eq!(world.route_metrics.searches_started, 0);

    // An edit far from everything the proof read keeps it (#1524 W4 item 1).
    let isolated = TileCoord::new(15, 15);
    world.economy.blocked_tiles.insert(isolated);
    world.collision_closed(aoe_core::TileRect::from_xywh(15, 15, 1, 1));
    assert_eq!(
        issue(&mut world, CX + 5, CX + 5),
        Err(GameWorldError::Unreachable)
    );
    assert_eq!(world.region_stats().searched, first.searched);
    assert!(world.region_stats().refusal_survived + world.region_stats().proof_survived > 0);

    let entrance = TileCoord::new(CX + 6, CY - RADIUS);
    world.economy.blocked_tiles.remove(&entrance);
    world.collision_opened(aoe_core::TileRect::from_xywh(entrance.x, entrance.y, 1, 1));
    assert_eq!(issue(&mut world, CX + 6, CX + 6), Ok(true));
}

/// The case `MAX_GROUP_ROUTE_RENEWALS` serves: a long way round to a near goal,
/// and ground inside the search that changes on every tick for longer than a
/// near wait. Each change restarts the search before its first leg.
#[test]
fn a_near_group_whose_search_is_restarted_every_tick_still_arrives() {
    let config = WorldConfig::new(1_024, 1_024, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    // Rows across the whole map with one gap each, left and right in turn.
    for (n, y) in (CY - RADIUS..CY).step_by(5).enumerate() {
        let gap = if n % 2 == 0 { CX - 60 } else { CX + 60 };
        for x in (0..1_024).filter(|x| !(gap..=gap + 3).contains(x)) {
            world.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    let start = TileCoord::new(CX - 3, CY - RADIUS - 3);
    let units = (0..6)
        .map(|n| {
            world
                .spawn_unit(PlayerId(3), tile_position(start.x + n, start.y))
                .unwrap()
        })
        .collect::<Vec<_>>();
    world
        .issue_formation_move(
            PlayerId(3),
            &units,
            aoe_core::Formation::Line,
            tile_position(CX, CY),
            false,
            false,
        )
        .unwrap();
    let changed = aoe_core::TileRect::from_xywh(start.x - 4, start.y - 2, 8, 1);
    for _ in 0..NEAR_ANSWER_TICKS + 300 {
        world.collision_closed(changed);
        world.advance();
    }
    assert_eq!(world.route_metrics.attribution.group_wait_renewals, 1);
    for _ in 0..12_000 {
        world.advance();
        if units.iter().all(|&id| !world.unit(id).unwrap().moving) {
            break;
        }
    }
    assert_eq!(world.route_metrics.expired, 0);
    for id in units {
        let at = world.unit(id).unwrap().position.tile_floor();
        let away = (at.x - CX).abs().max((at.y - CY).abs());
        assert!(away <= 8, "{id:?} stands at {at:?}");
    }
}

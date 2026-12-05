//! Route searches are shared fairly between players: one player's flood of
//! orders, or a search that cannot finish, never delays another player's.
//! Sealed searches use exact task goals: spreading a group's destinations can
//! make a shifted goal cheaper to reject, changing the intended search pressure.
use super::*;

/// A tight fair budget these tests set by hand (half the old 16,384 a
/// tick): the tick has no world budget any more, but a budget the fair pass
/// is given is still shared between players and searches.
pub(super) const FAIR_ROUTE_WORK_RESERVE: u32 = 8_192;
/// Ring radius: the sealed ground (139 x 139 tiles) is larger than the
/// planner's sealed-destination proof recognises, and its centre is a far
/// route (more than `NEAR_ROUTE_TILES`) from outside, exercising the far
/// search class with work that cannot finish before exploring the whole map.
pub(super) const RING: i32 = 70;

/// A uniform world whose tiles around `(cx, cy)` (radius `RING - 1`) are
/// sealed by a ring of blocked tiles. From the four outside tiles nearest the
/// centre no tile is nearer, so a route into the ring searches the whole map.
/// Area orders (`issue_move`) into the ring still search: only a contact
/// order is refused at issue when the region layer proves it sealed.
pub(super) fn sealed_ring_world(side: i32, cx: i32, cy: i32) -> GameWorld {
    let config = WorldConfig::new(side, side, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    for dx in -RING..=RING {
        for dy in -RING..=RING {
            if dx.abs() == RING || dy.abs() == RING {
                world
                    .economy
                    .blocked_tiles
                    .insert(TileCoord::new(cx + dx, cy + dy));
            }
        }
    }
    world
}

pub(super) fn tile_position(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).expect("tile")
}

/// One of the four outside tiles nearest the sealed centre.
pub(super) fn beside_ring(cx: i32, cy: i32, raw: i32) -> WorldPosition {
    let out = RING + 1;
    let [dx, dy] = [[0, -out], [0, out], [-out, 0], [out, 0]][(raw % 4) as usize];
    tile_position(cx + dx, cy + dy)
}

#[test]
fn one_players_route_flood_never_delays_another_players_order() {
    // Player 1 floods: every unit is sent into a sealed ring, a search that
    // cannot finish before it has explored the whole map.
    let mut world = sealed_ring_world(512, 250, 250);
    let mut flood = Vec::new();
    for raw in 0..60 {
        let id = world
            .spawn_unit(PlayerId(1), beside_ring(250, 250, raw))
            .expect("flood unit");
        world.planning_budget = Some(FAIR_ROUTE_WORK_RESERVE);
        assert!(
            world
                .issue_move(id, tile_position(250, 250))
                .expect("accepted")
        );
        flood.push(id);
    }
    world.advance();
    assert!(
        flood
            .iter()
            .all(|id| world.unit(*id).expect("unit").planning)
    );

    // Orders of other players issued while the flood still searches are
    // served by the same fair pass, in their first tick.
    for player in [PlayerId(0), PlayerId(2)] {
        let x = 60 + i32::from(player.0) * 40;
        let id = world
            .spawn_unit(player, tile_position(x, 60))
            .expect("player unit");
        world.planning_budget = Some(FAIR_ROUTE_WORK_RESERVE);
        assert!(
            world
                .issue_move(id, tile_position(x + 30, 90))
                .expect("accepted")
        );
        let start = world.unit(id).expect("unit").position;
        world.advance();
        let unit = world.unit(id).expect("unit");
        assert!(
            unit.moving,
            "{player:?} still waits behind another player's flood"
        );
        assert_ne!(
            unit.position, start,
            "{player:?} moved in the order's first tick"
        );
    }
}

#[test]
fn sustained_near_searches_cannot_starve_a_retained_far_search() {
    let mut world = sealed_ring_world(512, 200, 200);
    // A long wall keeps the far search from committing a cheap partial leg;
    // its fast attempt must finish with a retained frontier, not a walking route.
    for x in 0..512 {
        world.economy.blocked_tiles.insert(TileCoord::new(x, 110));
    }
    let near = (0..2)
        .map(|raw| {
            let id = world
                .spawn_unit(PlayerId(1), beside_ring(200, 200, raw))
                .unwrap();
            world.issue_move(id, tile_position(200, 200)).unwrap();
            id
        })
        .collect::<Vec<_>>();
    let far = world
        .spawn_unit(PlayerId(2), tile_position(200, 100))
        .unwrap();
    world.issue_move(far, tile_position(200, 200)).unwrap();
    world.planning_budget = Some(FAIR_ROUTE_WORK_RESERVE);
    world.advance();
    assert!(world.unit(far).unwrap().planning);
    let mut previous = world.units[world.lookup[&far]]
        .planner
        .as_deref()
        .unwrap()
        .work();
    // Reissue the near searches whenever they expire: pressure never subsides.
    for _ in 0..12 {
        for id in &near {
            if world.units[world.lookup[id]].order.is_none() {
                world.issue_move(*id, tile_position(200, 200)).unwrap();
            }
        }
        world.planning_budget = Some(FAIR_ROUTE_WORK_RESERVE);
        let fair_before = world.route_metrics.fair_work;
        world.advance();
        let unit = &world.units[world.lookup[&far]];
        let Some(planner) = &unit.planner else {
            assert!(matches!(
                unit.last_movement_error,
                Some(GameWorldError::PathBudgetExceeded | GameWorldError::Unreachable)
            ));
            return;
        };
        assert!(
            planner.work() > previous,
            "far route received no recurring share"
        );
        previous = planner.work();
        assert!(world.route_metrics.fair_work - fair_before <= u64::from(FAIR_ROUTE_WORK_RESERVE));
    }
}

/// No route caps (owner 11-25): every waiting search of a player is polled
/// every tick; none waits for another's slot or a share of a tick budget.
#[test]
fn every_waiting_search_advances_every_tick() {
    let mut world = sealed_ring_world(512, 250, 250);
    let ids = (0..10)
        .map(|raw| {
            let id = world
                .spawn_unit(PlayerId(1), beside_ring(250, 250, raw))
                .expect("unit");
            world
                .issue_move(id, tile_position(250, 250))
                .expect("accepted");
            id
        })
        .collect::<Vec<_>>();
    world.advance();
    let work = |world: &GameWorld, id: EntityId| {
        world.units[world.lookup[&id]]
            .planner
            .as_deref()
            .map(aoe_map::RoutePlanner::work)
    };
    let mut before: Vec<_> = ids.iter().map(|&id| work(&world, id)).collect();
    for _ in 0..3 {
        world.advance();
        let now: Vec<_> = ids.iter().map(|&id| work(&world, id)).collect();
        for (id, (was, is)) in ids.iter().zip(before.iter().zip(&now)) {
            // Searching on, a search spent work this tick; or it ended.
            if let (Some(was), Some(is)) = (was, is) {
                let waiting = world.waiting_for_route(world.lookup[id]);
                assert!(!waiting || is > was, "a waiting search was not polled");
            }
        }
        before = now;
    }
}

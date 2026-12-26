//! A body that stops over the edge of a tile no route can start from (the
//! water beside a bridge deck) plans from the passable tile it overlaps
//! (#1040); a body on passable ground plans from where it stands.
use super::*;
use crate::UnitKind;

#[test]
fn a_route_from_the_edge_of_water_starts_in_the_land_tile_it_overlaps() {
    let w = crate::game_world::terrain_fixtures::build("river").world;
    let passable = |tile: TileCoord| {
        w.unit_tile_passable(UnitKind::Villager, tile, &|| false)
            .unwrap_or(false)
    };
    let (land, water) = (0..w.config.height_tiles)
        .flat_map(|y| (0..w.config.width_tiles - 1).map(move |x| TileCoord::new(x, y)))
        .map(|land| (land, TileCoord::new(land.x + 1, land.y)))
        .find(|&(land, water)| passable(land) && !passable(water))
        .expect("fixture: land beside water");
    // Exactly on the shared edge: the position floors onto the water tile.
    let edge = WorldPosition::new(water.x * 1024, land.y * 1024 + 512);
    assert_eq!(edge.tile_floor(), water);
    let origin = w.route_origin(UnitKind::Villager, edge);
    assert_eq!(origin.tile_floor(), land);
    assert_eq!(origin, WorldPosition::new(water.x * 1024 - 1, edge.y));
    let inland = WorldPosition::new(land.x * 1024 + 512, edge.y);
    assert_eq!(w.route_origin(UnitKind::Villager, inland), inland);
}

fn worker_inside_a_footprint() -> (GameWorld, EntityId, WorldPosition, WorldPosition) {
    let mut w = GameWorld::new(WorldConfig::new(64, 64, Seed(0)).unwrap()).unwrap();
    let center = |y| WorldPosition::from_tile_center(TileCoord::new(24, y)).unwrap();
    let start = center(20);
    let id = w.spawn_villager(PlayerId(0), start).unwrap();
    w.insert_building(
        PlayerId(0),
        crate::BuildingKind::House,
        TileRect::from_xywh(24, 20, 2, 2),
        true,
    )
    .unwrap();
    assert_eq!(w.route_origin(UnitKind::Villager, start), center(19));
    (w, id, start, center(5))
}

fn assert_worker_arrives(w: &mut GameWorld, id: EntityId, goal: WorldPosition) {
    for _ in 0..1000 {
        w.advance();
        if w.unit(id).unwrap().position == goal {
            break;
        }
    }
    assert_eq!(w.unit(id).unwrap().position, goal);
    assert_eq!(w.route_metrics.stuck, 0);
}

#[test]
fn a_worker_trapped_on_a_footprint_can_still_take_an_exact_contact_order() {
    for prepared in [false, true] {
        let (mut w, id, start, goal) = worker_inside_a_footprint();
        if prepared {
            w.combat.planned_issue = w.plan_issue(id, goal).map(Box::new);
            assert!(w.combat.planned_issue.is_some());
        } else {
            // A drop-off checks for a known failure before issuing the walk.
            assert!(!w.reject_known_unreachable_task_move(id, goal.tile_floor(), None));
        }
        assert_eq!(w.issue_task_move(id, goal), Ok(true));
        assert_eq!(w.unit(id).unwrap().position, start);
        assert_worker_arrives(&mut w, id, goal);
        assert!(w.route_metrics.searches_started <= 1);
    }
}

#[test]
fn a_waiter_gets_to_validate_its_start_when_it_first_has_search_work() {
    let (mut w, id, _, goal) = worker_inside_a_footprint();
    w.fast_route_budget = Some(0);
    assert_eq!(w.issue_move(id, goal), Ok(true));
    w.serve_route_searches(0, &mut Vec::new());
    assert_eq!(w.route_metrics.stuck, 0);
    assert!(w.unit(id).unwrap().planning);
    assert_worker_arrives(&mut w, id, goal);
}

#[test]
fn a_wall_still_refuses_a_worker_leaving_a_footprint_without_a_search() {
    let (mut w, id, _, goal) = worker_inside_a_footprint();
    w.insert_building(
        PlayerId(0),
        crate::BuildingKind::StoneWall,
        TileRect::from_xywh(0, 10, 64, 1),
        true,
    )
    .unwrap();
    assert_eq!(
        w.issue_task_move(id, goal),
        Err(GameWorldError::Unreachable)
    );
    assert_eq!(w.route_metrics.stuck, 1);
    assert_eq!(w.route_metrics.searches_started, 0);
}

//! A body that stops over the edge of a tile no route can start from (the
//! water beside a bridge deck) plans from the passable tile it overlaps
//! (#1040); a body on passable ground plans from where it stands.
use super::*;
use crate::UnitKind;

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

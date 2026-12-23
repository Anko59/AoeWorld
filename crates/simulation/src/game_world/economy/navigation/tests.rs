use crate::{GameWorld, UnitKind};
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};
use aoe_map::RoutePlanner;

#[test]
fn the_order_determines_the_kind_of_search_even_when_the_camera_moves() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let route = |distance| {
        RoutePlanner::new(
            TileCoord::new(20, 20),
            TileCoord::new(20 + distance, 20),
            aoe_map::MAX_ROUTE_PLANNER_WORK,
        )
    };
    let order = route(40);
    assert!(!world.march_route(&order, UnitKind::Militia, owner));
    world.set_human_seats(&[owner]);
    assert!(world.march_route(&order, UnitKind::Militia, owner));
    for left in [20, 140] {
        world.set_human_views(&[crate::HumanView {
            player: owner,
            region: aoe_core::TileRect::from_xywh(left, 12, 64, 32),
            unit_zoom: true,
        }]);
        for player in [owner, PlayerId(1)] {
            assert!(world.march_route(&order, UnitKind::Militia, player));
            assert!(!world.march_route(&route(2), UnitKind::Militia, player));
            assert!(world.march_route(&route(3), UnitKind::Militia, player));
            assert!(!world.march_route(&route(12), UnitKind::Villager, player));
            assert!(world.march_route(&route(13), UnitKind::Villager, player));
        }
    }
}

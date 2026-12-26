use super::*;
use crate::{EnvironmentPageError, RoutePlannerPoll};

struct Priced(MapChunkGenerator, PortalAnswers);

impl RouteTerrain for Priced {
    fn march_graph(&self) -> Option<Graph<'_>> {
        Some((&self.1, 100, &self.0))
    }

    fn roads_near(&self, _: TileCoord, _: TileCoord) -> bool {
        true
    }

    fn road_way(
        &self,
        _: &ResourceOverlay,
        _: TileCoord,
        _: TileCoord,
        _: u64,
        _: &dyn Fn() -> bool,
    ) -> (Option<RoadWay>, u32) {
        // One unit of work for each comparison.
        (None, 1)
    }

    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.0.route_walkable(overlay, tile, cancelled)
    }

    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.0.route_edge_clear(from, to, cancelled)
    }

    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        self.0.route_step_cost(from, to, cancelled)
    }
}

#[test]
fn only_a_longer_detour_can_make_a_rejected_road_worth_another_look() {
    use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
    let generator = flat_terrain_with_water_wall(64, 32, 46);
    let ground = Priced(generator, PortalAnswers::default());
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(10, 4, 1, 1))
        .unwrap();
    let ask = |x| {
        let mut planner = RoutePlanner::new(
            TileCoord::new(1, 4),
            TileCoord::new(x, 4),
            crate::MAX_ROUTE_PLANNER_WORK,
        );
        assert!(matches!(
            planner.poll(&ground, &overlay, 8192, &|| false),
            RoutePlannerPoll::Path(_)
        ));
        planner.road_work()
    };
    // Both rays hit the footprint. The first goal is in the same open
    // chunk. The second requires a detour to the crossing at y = 46.
    assert_eq!(ask(29), 1);
    assert_eq!(ask(54), 2);
}

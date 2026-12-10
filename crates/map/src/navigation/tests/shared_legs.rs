//! Shared tile legs: a leg searched in one tick answers the same leg of a
//! later tick's order, never across a chunk that changed.
use super::long_routes_tests::flat_terrain_with_water_wall;
use super::*;
use crate::{
    MapChunkGenerator, PortalAnswers, ResourceKind, ResourceNode, RoutePlanner, RoutePlannerPoll,
    RouteTerrain,
};

/// The generator's ground, sharing legs through `answers` in `tick`.
struct Shared<'a> {
    generator: &'a MapChunkGenerator,
    answers: &'a PortalAnswers,
    tick: u64,
}

impl RouteTerrain for Shared<'_> {
    fn route_generator(&self) -> Option<&MapChunkGenerator> {
        Some(self.generator)
    }
    fn shared_legs(&self) -> Option<(&PortalAnswers, u64, u32)> {
        Some((self.answers, self.tick, 0))
    }
    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, crate::EnvironmentPageError> {
        self.generator.route_walkable(overlay, tile, cancelled)
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, crate::EnvironmentPageError> {
        self.generator.route_edge_clear(from, to, cancelled)
    }
    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, crate::EnvironmentPageError> {
        self.generator.route_step_cost(from, to, cancelled)
    }
}

const FROM: TileCoord = TileCoord::new(10, 20);
const TO: TileCoord = TileCoord::new(50, 20);

/// Every tile of the route from `FROM` to `TO` and the work it cost.
fn route(terrain: &Shared<'_>, overlay: &ResourceOverlay) -> (Vec<TileCoord>, u32) {
    let mut planner = RoutePlanner::new(FROM, TO, crate::MAX_ROUTE_PLANNER_WORK);
    let mut tiles = vec![FROM];
    loop {
        match planner.poll(terrain, overlay, 1 << 20, &|| false) {
            RoutePlannerPoll::Path(path) => tiles.extend(path.tiles.into_iter().skip(1)),
            RoutePlannerPoll::Complete => return (tiles, planner.work()),
            other => panic!("{other:?}"),
        }
        if tiles.last() == Some(&TO) && planner.is_terminal() {
            return (tiles, planner.work());
        }
    }
}

#[test]
fn a_leg_answers_later_ticks_the_way_it_was_found() {
    // A water wall at x = 30 with one gap at y = 50: the leg detours.
    let generator = flat_terrain_with_water_wall(64, 30, 50);
    let overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let at = |tick| Shared {
        generator: &generator,
        answers: &answers,
        tick,
    };
    let (found, work) = route(&at(5), &overlay);
    assert_eq!(found.last(), Some(&TO));
    assert!(found.iter().any(|tile| tile.y >= 50), "{found:?}");
    assert_eq!(answers.leg_counts(), (0, 1));
    // The same tick searches again: which worker finished first must not
    // decide another search's answer.
    assert_eq!(route(&at(5), &overlay), (found.clone(), work));
    assert_eq!(answers.leg_counts(), (0, 2));
    let (answered, cheap) = route(&at(6), &overlay);
    assert_eq!(answered, found);
    assert!(cheap * 4 < work, "{cheap} of {work}");
    assert_eq!(answers.leg_counts().0, 1);
}

#[test]
fn a_changed_chunk_under_a_leg_is_searched_again() {
    let generator = flat_terrain_with_water_wall(64, 30, 50);
    let mut overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let at = |tick| Shared {
        generator: &generator,
        answers: &answers,
        tick,
    };
    let (found, work) = route(&at(1), &overlay);
    let tree = ResourceNode::starting(TileCoord::new(20, 40), ResourceKind::Wood).unwrap();
    overlay.insert_starting_resource(&generator, tree).unwrap();
    let (again, searched) = route(&at(2), &overlay);
    assert_eq!(answers.leg_counts(), (0, 2));
    assert!(searched * 4 > work, "{searched} of {work}");
    assert!(!again.contains(&TileCoord::new(20, 40)), "{again:?}");
    assert_eq!(found.first(), again.first());
    // Forgotten legs answer nothing.
    answers.forget_before(3);
    assert!(answers.is_empty());
}

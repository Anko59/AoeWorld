//! A course goes round the land; the exact search only joins its turns.
use super::*;
use crate::navigation::{DIAGONAL_COST, ORTHOGONAL_COST};
use crate::{
    EnvironmentPageError, LandBucket, MAX_ROUTE_PLANNER_WORK, RegionTile, ResourceOverlay,
    RoutePlanner, RoutePlannerPoll, RouteTerrain,
};

const SIDE: i32 = 256;

/// A square sea whose water is `0`.
struct Sea(fn(i32, i32) -> bool);

impl Sea {
    fn wet(&self, tile: TileCoord) -> bool {
        (0..SIDE).contains(&tile.x) && (0..SIDE).contains(&tile.y) && self.0(tile.x, tile.y)
    }

    fn course(&self, from: TileCoord, to: TileCoord) -> Option<Vec<TileCoord>> {
        Regions::new(SIDE, SIDE, LandBucket::Small).course(self, from, to)
    }

    /// The cost of the route sailed by way of `turns`, and its search work.
    fn sail(&self, from: TileCoord, to: TileCoord, turns: Vec<TileCoord>) -> (u64, u32) {
        let mut planner = RoutePlanner::new(from, to, MAX_ROUTE_PLANNER_WORK);
        assert!(planner.awaits_course());
        planner.sail_by(turns);
        let (mut cost, mut at) = (0, from);
        for _ in 0..1_000 {
            match planner.poll(self, ResourceOverlay::empty(), 65_536, &|| false) {
                RoutePlannerPoll::Pending => {}
                RoutePlannerPoll::Path(path) => {
                    assert_eq!(path.tiles[0], at);
                    assert!(path.tiles.iter().all(|&tile| self.wet(tile)));
                    at = *path.tiles.last().unwrap();
                    cost += path.cost;
                }
                RoutePlannerPoll::Complete => {
                    assert_eq!(at, to);
                    return (cost, planner.work());
                }
                other => panic!("{other:?} at {at:?}"),
            }
        }
        panic!("no route after 1,000 polls, at {at:?}");
    }
}

impl RegionGround for Sea {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        if self.wet(tile) {
            RegionTile::Open
        } else {
            RegionTile::Blocked
        }
    }
    fn edge_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        self.wet(from) && self.wet(to)
    }
    fn gate_owner(&self, _: u32) -> u32 {
        ANY_PLAYER
    }
}

impl RouteTerrain for Sea {
    fn route_walkable(
        &self,
        _: &ResourceOverlay,
        tile: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Ok(self.wet(tile))
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Ok(self.wet(from) && self.wet(to))
    }
    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        Ok(if from.x == to.x || from.y == to.y {
            ORTHOGONAL_COST
        } else {
            DIAGONAL_COST
        })
    }
}

/// Land closes the way east with a bay open to the west: a wall and two arms.
fn bay(x: i32, y: i32) -> bool {
    let wall = (120..130).contains(&x) && (20..236).contains(&y);
    let arm = (20..26).contains(&y) || (230..236).contains(&y);
    !(wall || arm && (60..130).contains(&x))
}

const WEST: TileCoord = TileCoord::new(30, 128);
const EAST: TileCoord = TileCoord::new(220, 128);

#[test]
fn a_course_goes_round_a_bay_for_a_fraction_of_the_search() {
    let sea = Sea(bay);
    let turns = sea.course(WEST, EAST).unwrap();
    assert!(!turns.is_empty());
    let (straight_cost, straight_work) = sea.sail(WEST, EAST, Vec::new());
    let (cost, work) = sea.sail(WEST, EAST, turns.clone());
    assert!(
        work * 5 < straight_work && cost < straight_cost,
        "{turns:?}: work {work} of {straight_work}, cost {cost} of {straight_cost}"
    );
    // Round the southern arm, the shorter way: no route is shorter than this.
    let (tip, end) = (TileCoord::new(60, 236), TileCoord::new(130, 236));
    let least = heuristic(WEST, tip) + heuristic(tip, end) + heuristic(end, EAST);
    assert!(
        cost * 8 <= least * 9,
        "{turns:?}: cost {cost}, least {least}"
    );
}

#[test]
fn open_water_has_no_turns_and_two_seas_no_course() {
    let sea = Sea(|x, _| x != 128);
    assert_eq!(sea.course(WEST, TileCoord::new(90, 7)), Some(Vec::new()));
    assert_eq!(sea.course(WEST, EAST), None);
}

#[test]
fn a_turn_the_ship_cannot_reach_leaves_the_search_to_go_on_alone() {
    // A pond round (30, 32), in a sea of 64 x 64 tiles.
    let sea = Sea(|x, y| {
        let ring = (x - 30).abs().max((y - 32).abs());
        x < 64 && y < 64 && ring != 2
    });
    let (from, to) = (TileCoord::new(5, 32), TileCoord::new(60, 32));
    sea.sail(from, to, vec![TileCoord::new(30, 32)]);
}

#[test]
fn a_closed_turn_in_a_wide_sea_costs_no_flood_of_it() {
    let sea = Sea(|x, y| (x - 128).abs().max((y - 128).abs()) != 2);
    let turn = vec![TileCoord::new(128, 128)];
    let (_, work) = sea.sail(WEST, EAST, turn);
    // The whole sea is eight steps for each of its 65,536 tiles.
    assert!(work < 262_144, "work {work}");
}

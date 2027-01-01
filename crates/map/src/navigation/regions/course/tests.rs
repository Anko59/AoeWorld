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

/// Open ground with a wall at x = 100, until a gap opens in it.
struct Wall {
    gap: std::cell::Cell<bool>,
}

impl RegionGround for Wall {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        let inside = (0..SIDE).contains(&tile.x) && (0..SIDE).contains(&tile.y);
        if inside && (tile.x != 100 || self.gap.get() && tile.y == 16) {
            RegionTile::Open
        } else {
            RegionTile::Blocked
        }
    }
    fn edge_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        self.tile(from) == RegionTile::Open && self.tile(to) == RegionTile::Open
    }
    fn gate_owner(&self, _: u32) -> u32 {
        ANY_PLAYER
    }
}

#[test]
fn a_gap_that_opens_behind_a_walk_is_found_by_the_next_one() {
    let wall = Wall {
        gap: std::cell::Cell::new(false),
    };
    let mut regions = Regions::new(SIDE, SIDE, LandBucket::Small);
    let from = TileCoord::new(90, 16);
    let mut rounds = Rounds::new(crate::ANY_PLAYER, from);
    let mut beside_wall = false;
    for _ in 0..6 {
        let visit = regions.next_round(&wall, &mut rounds, &|_| true).unwrap();
        beside_wall |= visit.chunk == (3, 0);
        assert!(visit.entry.x < 100);
    }
    assert!(beside_wall, "the wall's chunk was read before the gap");
    wall.gap.set(true);
    let gap = TileCoord::new(100, 16);
    regions.invalidate(gap, TileCoord::new(101, 17));
    let mut left = 0;
    while regions.next_round(&wall, &mut rounds, &|_| true).is_some() {
        left += 1;
    }
    // Four columns of eight chunks lie on this side; six were read.
    assert_eq!(left, 4 * 8 - 6);
    let mut rounds = Rounds::new(crate::ANY_PLAYER, from);
    let mut beyond = 0;
    while let Some(visit) = regions.next_round(&wall, &mut rounds, &|_| true) {
        beyond += usize::from(visit.chunk.0 > 3);
    }
    // All four columns of chunks east of the wall's.
    assert_eq!(beyond, 4 * 8);
}

#[test]
fn dock_closure_and_exhausted_proofs_preserve_course_turns() {
    let regions = || Regions::new(SIDE, SIDE, LandBucket::Small);
    let sealed = Sea(|x, y| (x - 220).abs().max((y - 128).abs()) != 3);
    use crate::RegionReachability;
    assert_eq!(
        regions().reachable_bounded(&sealed, ANY_PLAYER, WEST, EAST, 64),
        RegionReachability::Unreachable
    );
    assert_eq!(
        regions().reachable_bounded(&Sea(bay), ANY_PLAYER, WEST, EAST, 1),
        RegionReachability::Unknown
    );
    for sea in [sealed, Sea(bay), Sea(|_, _| true)] {
        let expected = regions().search_course(&sea, WEST, EAST);
        for limit in [1, 64] {
            let mut cache = regions();
            for _ in 0..2 {
                assert_eq!(cache.checked_course(&sea, WEST, EAST, limit), expected);
            }
        }
    }
}

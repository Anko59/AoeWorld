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

#[test]
fn rounds_reach_each_region_once_the_nearest_way_first() {
    // Open but for a wall at x = 100 with one gap at the bottom.
    let sea = Sea(|x, y| x != 100 || y > 250);
    let mut regions = Regions::new(SIDE, SIDE, LandBucket::Small);
    let from = TileCoord::new(90, 16);
    let mut rounds = Rounds::new(crate::ANY_PLAYER, from);
    let mut visits = Vec::new();
    while let Some(visit) = regions.next_round(&sea, &mut rounds, &|_| true) {
        assert!(regions.visited(&visit, visit.entry));
        visits.push(visit);
    }
    assert!(visits.windows(2).all(|pair| pair[0].cost <= pair[1].cost));
    // Eight chunks a side; the wall cuts every chunk it stands in but the last.
    assert_eq!(visits.len(), 64 + 7);
    let behind = visits.iter().find(|visit| visit.entry.x > 100).unwrap();
    // By way of the gap in the last chunk, though it lies ten tiles from the start.
    assert!(behind.cost >= heuristic(from, TileCoord::new(100, 223)));
}

#[test]
fn rounds_do_not_enter_ground_nobody_knows() {
    let sea = Sea(|_, _| true);
    let mut regions = Regions::new(SIDE, SIDE, LandBucket::Small);
    let mut rounds = Rounds::new(crate::ANY_PLAYER, TileCoord::new(16, 16));
    let mut chunks = Vec::new();
    while let Some(visit) = regions.next_round(&sea, &mut rounds, &|(x, y)| x < 2 && y < 2) {
        chunks.push(visit.chunk);
    }
    chunks.sort_unstable();
    assert_eq!(chunks, [(0, 0), (0, 1), (1, 0), (1, 1)]);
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

/// Open ground, a wall at x = 100 and in it a gate of player 2.
struct Gated;

const GATE: TileCoord = TileCoord::new(100, 16);

impl RegionGround for Gated {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        let inside = (0..SIDE).contains(&tile.x) && (0..SIDE).contains(&tile.y);
        match tile {
            GATE => RegionTile::Gate(7),
            _ if inside && tile.x != GATE.x => RegionTile::Open,
            _ => RegionTile::Blocked,
        }
    }
    fn edge_clear(&self, _: TileCoord, _: TileCoord) -> bool {
        true
    }
    fn gate_owner(&self, _: u32) -> u32 {
        2
    }
}

#[test]
fn a_finished_walk_speaks_for_its_own_ground_but_not_for_a_foreign_gate() {
    let (west, east) = (TileCoord::new(20, 200), TileCoord::new(220, 40));
    let walk = |player, from| {
        let mut regions = Regions::new(SIDE, SIDE, LandBucket::Small);
        let mut rounds = Rounds::new(player, from);
        while regions.next_round(&Gated, &mut rounds, &|_| true).is_some() {}
        [west, GATE, east].map(|at| regions.seen_all_from(&Gated, &rounds, at))
    };
    // Player 1 does not pass the gate, and its owner does.
    assert_eq!(walk(1, west), [true, false, false]);
    assert_eq!(walk(2, west), [true, true, true]);
    // From inside it player 1 left to both sides: whoever stands on one of
    // them reaches no more than that, one in the gate asks for itself.
    assert_eq!(walk(1, GATE), [true, false, true]);
}

/// Open ground that counts how many of its tiles were read.
struct Counted(std::cell::Cell<u32>);

impl RegionGround for Counted {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        self.0.set(self.0.get() + 1);
        if (0..SIDE).contains(&tile.x) && (0..SIDE).contains(&tile.y) {
            RegionTile::Open
        } else {
            RegionTile::Blocked
        }
    }
    fn edge_clear(&self, _: TileCoord, _: TileCoord) -> bool {
        true
    }
    fn gate_owner(&self, _: u32) -> u32 {
        ANY_PLAYER
    }
}

#[test]
fn the_last_step_of_a_walk_reads_no_more_ground_than_the_others() {
    let ground = Counted(std::cell::Cell::new(0));
    let mut regions = Regions::new(SIDE, SIDE, LandBucket::Small);
    let mut rounds = Rounds::new(crate::ANY_PLAYER, TileCoord::new(16, 16));
    let mut steps = Vec::new();
    loop {
        // All ground may have changed since the last step.
        regions.invalidate(TileCoord::new(0, 0), TileCoord::new(SIDE, SIDE));
        ground.0.set(0);
        let visit = regions.next_round(&ground, &mut rounds, &|_| true);
        steps.push(ground.0.get());
        if visit.is_none() {
            break;
        }
    }
    let last = steps.pop().unwrap();
    assert_eq!(steps.len(), 64);
    let most = steps.into_iter().max().unwrap();
    assert!(
        last <= most,
        "the last read {last} tiles, others up to {most}"
    );
}

#[test]
fn rounds_from_two_places_differ_in_their_state() {
    let sea = Sea(|_, _| true);
    let mut regions = Regions::new(32, 32, LandBucket::Small);
    let mut walk = |x| {
        let mut rounds = Rounds::new(crate::ANY_PLAYER, TileCoord::new(x, 5));
        assert!(regions.next_round(&sea, &mut rounds, &|_| true).is_some());
        rounds
    };
    let (one, other) = (walk(5), walk(6));
    // One region seen and no way open, both of them.
    assert_eq!(one.state().2, other.state().2);
    assert_ne!(one.state().0, other.state().0);
    assert_ne!(one.state().1, other.state().1);
}

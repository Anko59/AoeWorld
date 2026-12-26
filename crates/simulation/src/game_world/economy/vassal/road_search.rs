//! Resumable A*: one heap pop, traceback edge or laid site per operation.
use super::plan::Site;
use super::road_cache::Lookup;
use super::roads::View;
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};
const EXPANSIONS: usize = 40_000;
const NEW_BRIDGE_COST: u32 = 60;
const BRIDGE_TILE_COST: u32 = 3;
const DIRS: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
const TURN: u32 = 3;
type State = (TileCoord, u8);
type Priority = Reverse<(u32, u32, i32, i32, u8)>;

/// Each incoming direction has its own cost and traceback. Heading 4
/// denotes a start and always has cost zero and no parent.
#[derive(Clone, Copy)]
struct Arrival {
    cost: u32,
    from: TileCoord,
    heading: u8,
    bridge: bool,
}

#[derive(Default)]
struct Tile {
    arrivals: [Option<Arrival>; 4],
    /// The cheapest full expansion of this tile in one poll.
    expanded_at: usize,
    expanded_cost: u32,
}

/// A weighted survey already commits to the first arrival from any
/// direction. Its heap never contains a superseded offer, so all it
/// needs per tile is a parent (none at a start) and the bridge flag.
enum Paths {
    First(Lookup<TileCoord, Option<(State, bool)>>),
    ByHeading(Lookup<TileCoord, Tile>),
}

pub(super) struct Search {
    pub(super) node: TileRect,
    tier: u8,
    aim: Option<TileCoord>,
    aim_weight: u32,
    heap: BinaryHeap<Priority>,
    paths: Paths,
    poll_start: usize,
    settled: usize,
    phase: u8,
    at: Option<State>,
    tiles: Vec<TileCoord>,
    spans: Vec<(TileCoord, TileCoord)>,
    banks: BTreeSet<TileCoord>,
    cursor: usize,
    /// A running fold of every push and pop, hashed in place of the
    /// lookup-only table. One multiply per word: a cryptographic hasher fed
    /// a few bytes per expanded tile cost as much as the search itself.
    history: u64,
}
impl Search {
    pub(super) fn new(view: &View<'_>, starts: &[TileCoord], node: TileRect, tier: u8) -> Self {
        let aim = starts.first().and_then(|&s| nearest_goal(&view.goals, s));
        let weighted = !view.w.vision.human_seats.is_empty()
            && !view.w.vision.human_seats.contains(&view.player);
        let mut search = Self {
            node,
            tier,
            aim,
            // A Vassal can build a good road without proving a cheapest
            // route. Bias AI surveys towards the standing network.
            aim_weight: if weighted { 8 } else { 1 },
            paths: if weighted {
                Paths::First(Lookup::default())
            } else {
                Paths::ByHeading(Lookup::default())
            },
            heap: BinaryHeap::new(),
            poll_start: 0,
            settled: 0,
            phase: 0,
            at: None,
            tiles: Vec::new(),
            spans: Vec::new(),
            banks: BTreeSet::new(),
            cursor: 0,
            history: 0,
        };
        // An endpoint already beside the network is joined where it touches.
        let touching: Vec<TileCoord> = starts
            .iter()
            .copied()
            .filter(|t| view.goals.contains(t) && view.walkable(*t))
            .collect();
        let starts = if touching.is_empty() {
            starts
        } else {
            &touching[..]
        };
        for &t in starts
            .iter()
            .filter(|t| view.walkable(**t) && !view.dead.contains(*t))
        {
            search.record((t, 4), 0, None);
            match &mut search.paths {
                Paths::First(paths) => {
                    paths.insert(t, None);
                }
                Paths::ByHeading(paths) => {
                    paths.entry(t).or_default();
                }
            }
            search.heap.push(Reverse((search.h(t), 0, t.y, t.x, 4)));
        }
        // Try straight runs toward the nearest join first. Leave the
        // heap untouched for a river or an obstacle that needs a detour.
        if search.aim_weight > 1
            && search.aim.is_some()
            && let Some(&Reverse((_, _, y, x, _))) = search.heap.peek()
        {
            search.tiles.push(TileCoord::new(x, y));
            search.phase = 4;
        }
        search
    }

    /// Even one live building can change a bridge probe between polls.
    /// Settled counts increase strictly on each expansion, so one stamp
    /// invalidates every earlier expansion without clearing the table.
    pub(super) fn begin_poll(&mut self) {
        self.poll_start = self.settled;
    }

    fn relax(&mut self, (to, d): State, total: u32, parent: State, bridge: bool) {
        match &mut self.paths {
            Paths::First(paths) => {
                let std::collections::hash_map::Entry::Vacant(slot) = paths.entry(to) else {
                    return;
                };
                slot.insert(Some((parent, bridge)));
            }
            Paths::ByHeading(paths) => {
                let previous = &mut paths.entry(to).or_default().arrivals[usize::from(d)];
                if previous.is_some_and(|arrival| arrival.cost <= total) {
                    return;
                }
                *previous = Some(Arrival {
                    cost: total,
                    from: parent.0,
                    heading: parent.1,
                    bridge,
                });
            }
        }
        self.record((to, d), total, Some((parent, bridge)));
        self.heap
            .push(Reverse((total + self.h(to), total, to.y, to.x, d)));
    }

    fn h(&self, t: TileCoord) -> u32 {
        self.aim_weight
            * self
                .aim
                .map_or(0, |a| ((t.x - a.x).abs() + (t.y - a.y).abs()) as u32)
    }
    fn fold(&mut self, word: u64) {
        self.history = (self.history ^ word)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }
    fn fold_state(&mut self, tag: u64, (tile, heading): State, extra: u64) {
        self.fold((tag << 56) | (u64::from(heading) << 48) | extra);
        self.fold((u64::from(tile.x as u32) << 32) | u64::from(tile.y as u32));
    }
    fn record(&mut self, state: State, cost: u32, parent: Option<(State, bool)>) {
        self.fold_state(1, state, u64::from(cost));
        match parent {
            Some((p, b)) => self.fold_state(3, p, u64::from(b)),
            None => self.fold(0),
        }
    }
    pub(super) fn hash(&self, h: &mut blake3::Hasher) {
        h.update(&self.history.to_le_bytes());
        h.update(&self.aim_weight.to_le_bytes());
        h.update(
            format!(
                "{:?}",
                (
                    self.node,
                    self.tier,
                    self.aim,
                    self.settled,
                    self.phase,
                    self.at,
                    &self.tiles,
                    &self.spans,
                    &self.banks,
                    self.cursor
                )
            )
            .as_bytes(),
        );
    }
    pub(super) fn step(&mut self, view: &mut View<'_>) -> Option<bool> {
        match self.phase {
            0 => self.expand(view),
            4 => {
                self.approach_network(view);
                None
            }
            1 => {
                let at = self.at?;
                if at.1 != 4 {
                    let (prev, bridge) = match &self.paths {
                        Paths::First(paths) => paths[&at.0]?,
                        Paths::ByHeading(paths) => {
                            let arrival = paths[&at.0].arrivals[usize::from(at.1)]?;
                            ((arrival.from, arrival.heading), arrival.bridge)
                        }
                    };
                    if bridge {
                        self.spans.push((prev.0, at.0));
                        self.banks.extend([prev.0, at.0]);
                    }
                    self.tiles.push(prev.0);
                    self.at = Some(prev);
                } else {
                    self.phase = 2;
                    self.cursor = 0;
                }
                None
            }
            2 => {
                if let Some(&tile) = self.tiles.get(self.cursor) {
                    self.cursor += 1;
                    if !self.banks.contains(&tile) {
                        view.lay(tile, self.tier);
                    }
                } else {
                    self.phase = 3;
                    self.cursor = 0;
                }
                None
            }
            _ => {
                if let Some(&(a, b)) = self.spans.get(self.cursor) {
                    self.cursor += 1;
                    let (from, to) = if (a.x, a.y) <= (b.x, b.y) {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    if view.planned_spans.insert((from, to)) {
                        view.out.push(Site {
                            end: Some(to),
                            ..Site::new(BuildingKind::Bridge, from, self.tier)
                        });
                    }
                    view.goals.extend([a, b]);
                    let len = (a.x - b.x).abs().max((a.y - b.y).abs()) as u32 + 1;
                    view.fixed.insert(a, (b, len));
                    view.fixed.insert(b, (a, len));
                    None
                } else {
                    Some(true)
                }
            }
        }
    }
    /// One edge per poll operation, including the handoff to search.
    /// No construction until an actual network tile has been reached.
    fn approach_network(&mut self, view: &mut View<'_>) {
        if let (Some(&at), Some(goal)) = (self.tiles.last(), self.aim) {
            if view.goals.contains(&at) {
                if !view.rooted {
                    view.goals.clear();
                    view.goals.insert(at);
                    view.rooted = true;
                }
                self.tiles.reverse();
                self.phase = 2;
                return;
            }
            let step_x = TileCoord::new(at.x + (goal.x - at.x).signum(), at.y);
            let step_y = TileCoord::new(at.x, at.y + (goal.y - at.y).signum());
            for to in [step_x, step_y] {
                if to != at
                    && !view.dead.contains(&to)
                    && view.walkable(to)
                    && view.crossable(at, to)
                {
                    self.tiles.push(to);
                    return;
                }
            }
        }
        self.tiles.clear();
        self.phase = 0;
    }

    fn expand(&mut self, view: &mut View<'_>) -> Option<bool> {
        let Some(Reverse((_, cost, y, x, heading))) = self.heap.pop() else {
            // Everything this search reached is cut off from the network
            // (asia-10: such floods were 78% of all road-search work, each
            // repeated for every endpoint in the same pocket).
            match &self.paths {
                Paths::First(paths) => view.dead.extend(paths.keys().copied()),
                Paths::ByHeading(paths) => view.dead.extend(paths.keys().copied()),
            }
            return Some(false);
        };
        self.fold_state(2, (TileCoord::new(x, y), heading), u64::from(cost));
        let tile = TileCoord::new(x, y);
        let here = (tile, heading);
        let record = match &mut self.paths {
            Paths::First(_) => None,
            Paths::ByHeading(paths) => {
                let record = paths.get_mut(&tile)?;
                if heading != 4 && record.arrivals[usize::from(heading)]?.cost < cost {
                    return None;
                }
                Some(record)
            }
        };
        let seen = record
            .as_ref()
            .is_some_and(|r| r.expanded_at > self.poll_start);
        if !seen && view.goals.contains(&tile) {
            if !view.rooted {
                view.goals.clear();
                view.goals.insert(tile);
                view.rooted = true;
            }
            self.at = Some(here);
            self.tiles.push(tile);
            self.phase = 1;
            return None;
        }
        self.settled += 1;
        if self.settled > EXPANSIONS {
            return Some(false);
        }
        // A cheaper or equal expansion already offered the fixed bridge at
        // no turn penalty and every open edge at most TURN above its cost.
        // Only going straight can beat those offers. Keep every pop, fold
        // and settled count so both cadence and strict ties stay identical.
        let mut straight_only = false;
        if let Some(record) = record {
            straight_only = seen && heading != 4 && record.expanded_cost <= cost;
            if straight_only {
                if cost - record.expanded_cost >= TURN {
                    return None;
                }
            } else {
                record.expanded_at = self.settled;
                record.expanded_cost = cost;
            }
        }
        if !straight_only && let Some(&(other, len)) = view.fixed.get(&tile) {
            let d = match ((other.x - tile.x).signum(), (other.y - tile.y).signum()) {
                (-1, _) => 1,
                (1, _) => 2,
                (_, 1) => 3,
                _ => 0,
            };
            // Crossing a bridge already laid costs only its walk.
            self.relax((other, d), cost + len.max(1), here, true);
        }
        for (d, (dx, dy)) in DIRS.into_iter().enumerate() {
            let d = d as u8;
            if straight_only && heading != d {
                continue;
            }
            let turn = if heading != 4 && heading != d {
                TURN
            } else {
                0
            };
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            let (to, step, bridge) = if view.walkable(next) && view.crossable(tile, next) {
                (next, 1, false)
            } else if matches!(view.w.terrain(), crate::Terrain::Map { .. })
                && !view.avoid.contains(&next)
                && view.building_at(next).is_none()
                && !view.passable(next)
            {
                // Water (or other barrier) ahead: look for the far bank.
                // Stop at the first bank or the actual bridge geometry limit.
                let far = (2..)
                    .map(|k| (k, TileCoord::new(tile.x + dx * k, tile.y + dy * k)))
                    .take_while(|&(_, bank)| aoe_core::BridgeSpan::new(tile, bank).is_some())
                    .find_map(|(k, m)| {
                        if view.free(m) {
                            Some((k, m))
                        } else if view.passable(m) || view.building_at(m).is_some() {
                            Some((0, m))
                        } else {
                            None
                        }
                    });
                match far {
                    Some((k, m)) if k > 0 && view.bridgeable(tile, m) => {
                        (m, NEW_BRIDGE_COST + BRIDGE_TILE_COST * (k as u32 - 1), true)
                    }
                    _ => continue,
                }
            } else {
                continue;
            };
            if view.dead.contains(&to) {
                continue;
            }
            self.relax((to, d), cost + step + turn, here, bridge);
        }

        None
    }
}

/// Goals are ordered by x then y. Seed a bound on each side of the start,
/// then stop each scan as soon as its x distance alone exceeds that bound.
fn nearest_goal(goals: &BTreeSet<TileCoord>, start: TileCoord) -> Option<TileCoord> {
    let pivot = TileCoord::new(start.x, i32::MIN);
    let rank = |g: TileCoord| {
        (
            super::super::placement::distance_squared(g, start),
            g.y,
            g.x,
        )
    };
    let mut left = goals.range(..pivot).rev();
    let mut right = goals.range(pivot..);
    let mut best = left
        .clone()
        .next()
        .into_iter()
        .chain(right.clone().next())
        .copied()
        .min_by_key(|&g| rank(g))?;
    let mut scan = |tiles: &mut dyn Iterator<Item = &TileCoord>| {
        for &g in tiles {
            if u64::from(g.x.abs_diff(start.x)).pow(2) > rank(best).0 {
                break;
            }
            if rank(g) < rank(best) {
                best = g;
            }
        }
    };
    scan(&mut left);
    scan(&mut right);
    Some(best)
}

#[cfg(test)]
#[path = "../../tests/economy/vassal/planning/headings.rs"]
mod tests;

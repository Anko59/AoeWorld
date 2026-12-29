//! Bounded, canonical search for a firing tile in the attacker's component.
use super::{MELEE_RANGE_SUBUNITS, tick::Goal};
mod batch;
mod closed;
mod costs;
use costs::{NEIGHBOURS, step_mask};
mod crowd;
use crate::{GameUnit, GameWorld, GameWorldError};
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};
use aoe_map::RegionReachability;
pub(crate) use crowd::Crowd;
pub(crate) use refused::Refused;
pub(crate) use sealed::{GroundChanges, Sealed};
use std::collections::BTreeSet;

/// Bounds both search work and retained frontier entries, independent of map size.
const MAX_ATTACK_SEARCH_TILES: usize = 1_024;
/// The individual search and the shared proof must agree on when a
/// search is full. This applies independently to each search.
fn search_full(tiles: usize) -> bool {
    tiles >= MAX_ATTACK_SEARCH_TILES
}

/// Extra walking worth taking instead of breaking a building along the line.
const ATTACK_DETOUR_SLACK: u64 = 6 * MELEE_RANGE_SUBUNITS as u64;
/// Targets within this many tiles are checked for reachability on the region layer.
const REGION_PROOF_TILES: i64 = 400;
/// Candidate tiles proven on the region layer per search, so a target in a
/// sealed pocket costs a bounded number of proofs.
const MAX_HIERARCHY_PROOFS: u32 = 4;
/// A melee attacker that finds every spot round its target taken waits
/// only within this many tiles of its reach; farther off it walks up.
const CROWD_WAIT_TILES: i64 = 4;
/// A far firing tile is reused while the target keeps its tile and the
/// attacker is farther than this: the local search could not meet it anyway.
pub(crate) const FAR_REUSE_TILES: i64 = 64;

/// The firing tile of a far search, valid for one target tile.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FarAttack {
    pub(crate) centre: TileCoord,
    pub(crate) destination: WorldPosition,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FiringArea {
    FarApproach,
    Acquisition,
}

impl FiringArea {
    fn needs_proof(self, previous: u32) -> bool {
        self == Self::Acquisition || previous < MAX_HIERARCHY_PROOFS
    }
}

/// Why a search found no firing tile yet: every free spot is taken.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SearchWait {
    Crowded,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AttackSearch {
    rendezvous: bool,
    pub(crate) destination: Option<WorldPosition>,
    /// The local search hit its cap and the far fallback decided.
    pub(crate) far: bool,
    /// The local search proved a substantial detour over the direct approach.
    pub(crate) detour: bool,
    /// Unit congestion deferred this search at a unit contact.
    pub(crate) wait: Option<SearchWait>,
    /// `destination` was chosen because its spot was free: an attacker
    /// earlier in the same loop may since have taken it. Far tiles and a
    /// crowd's preferred spot are never free by design.
    pub(crate) free_spot: bool,
    /// A far answer whose local search met no tile in range at all.
    pub(crate) sealed: Option<Sealed>,
    /// Further free spots in clear line, nearest first, proved by the
    /// prefetch for when an earlier attacker takes `destination`.
    pub(crate) spares: [Option<WorldPosition>; SPARE_SPOTS],
}

/// Free spots a prefetched melee search keeps besides its own.
pub(crate) const SPARE_SPOTS: usize = 3;

impl AttackSearch {
    fn none() -> Self {
        Self {
            destination: None,
            rendezvous: false,
            far: false,
            detour: false,
            wait: None,
            free_spot: false,
            sealed: None,
            spares: [None; SPARE_SPOTS],
        }
    }

    fn to(destination: Option<WorldPosition>, free_spot: bool) -> Self {
        Self {
            destination,
            free_spot,
            ..Self::none()
        }
    }

    pub(crate) fn may_need_breach(&self) -> bool {
        self.wait.is_none() && (self.detour || self.far || self.destination.is_none())
    }

    /// Whether ground that opens leaves this answer as it is: a free place by
    /// a short way, or a place to gather. A place that was taken is not: the
    /// opening may leave a free one.
    fn outlives_opening(&self) -> bool {
        (self.free_spot || self.rendezvous) && !self.may_need_breach()
    }

    pub(super) fn may_have_short_detour(&self) -> bool {
        self.destination.is_some()
    }
}

impl GameWorld {
    /// Search outward from the attacker, prioritizing travel distance plus a
    /// lower bound on distance still needed to reach attack range. Reaching a
    /// tile proves connectivity; merely being passable near the target does not.
    pub(crate) fn attack_search(
        &mut self,
        id: EntityId,
        goal: &Goal,
    ) -> Result<AttackSearch, GameWorldError> {
        // Revalidate reserved spots in order. A rendezvous is a preference
        // until the pursuer closes in, like a distant or crowded goal.
        self.combat.stats.attack_searches += 1;
        // When its spot was taken, the next free spot the prefetch proved
        // stands in for a fresh search: in a large melee most attackers
        // prefetch the same nearest spot (#1524 live game, rising
        // attack_position_search).
        let cached = self
            .combat
            .prefetched
            .remove(&id)
            .filter(|(at, _)| at == goal)
            .and_then(|(_, search)| {
                let free = |spot: WorldPosition| self.interaction_point_free(id, spot);
                if !search.free_spot || search.destination.is_none_or(free) {
                    return Some(search);
                }
                let spare = search
                    .spares
                    .iter()
                    .flatten()
                    .copied()
                    .find(|&at| free(at))?;
                Some(AttackSearch {
                    destination: Some(spare),
                    spares: [None; SPARE_SPOTS],
                    ..search
                })
            });
        #[cfg(test)]
        if cached.is_some() {
            self.combat.prefetch_used += 1;
        }
        let search = match cached.or_else(|| self.sealed_answer(id, goal)) {
            Some(search) => search,
            None => {
                let mut crowd = None;
                let result = self.attack_search_core(id, goal, &mut crowd, None)?;
                if let Some(crowd) = crowd {
                    self.combat.crowds.insert(id, crowd);
                }
                result
            }
        };
        self.keep_sealed(id, goal, search);
        self.route_metrics.field_rallies += u64::from(search.rendezvous);
        #[cfg(test)]
        if search.wait == Some(SearchWait::Crowded) {
            self.combat.waits += 1;
        }
        Ok(search)
    }

    fn search_with_proof(
        &self,
        id: EntityId,
        goal: &Goal,
        crowd: &mut Option<Crowd>,
        batch: Option<&mut batch::Blocked>,
        closed: bool,
    ) -> Result<AttackSearch, GameWorldError> {
        let unit = self.unit(id).ok_or(GameWorldError::UnknownEntity)?;
        let stats = self.unit_state_stats(&unit);
        let (min, range) = self.native_attack_ranges(unit.player, &stats);
        if let Some(at) = self.field_rendezvous(&unit, goal, min, range) {
            return Ok(AttackSearch {
                rendezvous: true,
                ..AttackSearch::to(Some(at), false)
            });
        }
        let origin = unit.position.tile_floor();
        let mut spots = self
            .melee_attack_positions(&unit)
            .then(|| self.melee_positions(&unit, range, goal));
        if spots.is_none()
            && let Some(at) = self.direct_firing_place(&unit, goal, min, range)
        {
            return Ok(AttackSearch::to(Some(at), true));
        }
        // Spots are nearest first. Only the first four free ones get the
        // cheap straight-line proof, so test them lazily: the rest are needed
        // only by the bounded search below.
        let mut free = Vec::new();
        let mut melee = None;
        if let Some(points) = &mut spots {
            let mut nearest = None;
            for at in points.by_ref() {
                nearest.get_or_insert(at);
                if !self.contact_open(&unit, goal, at) {
                    continue;
                }
                free.push(at);
                if self.interaction_line_clear(unit.kind, unit.position, at) {
                    return Ok(AttackSearch::to(Some(at), true));
                }
                if free.len() == 4 {
                    break;
                }
            }
            let Some(nearest) = nearest else {
                return Ok(AttackSearch::none());
            };
            if free.is_empty() {
                // In a crowd the endpoint is a preference. Static route
                // admission and physical sweeps still prove every step. An
                // attacker still far off walks up and chooses again there:
                // the spots it saw taken may be free when it arrives.
                let near = range + CROWD_WAIT_TILES * MELEE_RANGE_SUBUNITS;
                if self.crowded_melee_contact(id, goal)
                    || goal.distance_squared(unit.position) > near * near
                {
                    return Ok(AttackSearch::to(Some(nearest), false));
                }
                return Ok(AttackSearch {
                    wait: Some(SearchWait::Crowded),
                    ..AttackSearch::none()
                });
            }
        }
        // The nearest free positions on a melee ring have already passed
        // static checks. Only shortcut the second search when no
        // building needs breaching and the land is proved connected.
        if !unit.kind.is_naval()
            && self.has_route_navigation()
            && let Some(&first) = free.first()
            && self.bends_around_ground(&unit, goal, first)
        {
            return Ok(AttackSearch::to(Some(first), true));
        }
        if closed && spots.is_some() && range <= MELEE_RANGE_SUBUNITS {
            return self.far_search(&unit, goal, min, range, None);
        }
        if let Some(points) = spots {
            free.extend(points.filter(|&at| self.contact_open(&unit, goal, at)));
            melee = Some(free);
        }
        let _span = self
            .planning_probe
            .as_ref()
            .and_then(|p| p.movement_span("attack_position_search"));
        let mut free_tile = self.firing_check(&unit, batch);
        // A capped search visits the same in-range tiles until its ground,
        // origin or goal changes. Recheck those tiles against today's free
        // contact points, including reservations from earlier attackers.
        if let Some(previous) = self.combat.crowds.get(&id)
            && previous.still_full(self, &unit, goal, (min, range), |at| {
                if let Some(points) = &melee {
                    points.iter().any(|p| p.tile_floor() == at.tile_floor())
                } else {
                    free_tile(at)
                }
            })
        {
            return self.far_search(&unit, goal, min, range, None);
        }
        let mut occupied = Vec::new();
        let estimate = |at: WorldPosition| {
            // Diagonal steps cost 1448 rather than sqrt(2)*1024. This small
            // discount keeps the Euclidean lower bound below that grid cost.
            (goal.distance_squared(at) as u64)
                .isqrt()
                .saturating_sub(range as u64)
                * 999
                / 1000
        };
        // Only point reads and writes: the heap alone orders the search.
        let mut reached = costs::Costs::new(origin);
        let mut frontier = costs::Frontier::new(origin, estimate(unit.position));
        let mut expanded = 0;
        let mut capped = false;
        // Every tile reached, and whether any of them was in range: the
        // proof a sealed answer keeps (`sealed.rs`).
        let mut area = TileRect::new(origin, origin);
        let mut met_range = false;
        let detour_limit = estimate(unit.position) + ATTACK_DETOUR_SLACK;
        'search: while let Some((cost, tile)) = frontier.pop() {
            let TileCoord { x, y } = tile;
            if reached.get(tile) != cost {
                continue;
            }
            let at = WorldPosition::from_tile_center(tile)
                .map_err(|_| GameWorldError::InvalidPosition)?;
            let distance = goal.distance_squared(at);
            if distance <= range * range && distance >= min * min {
                met_range = true;
                let destination = if let Some(points) = &melee {
                    points.iter().copied().find(|p| p.tile_floor() == tile)
                } else if free_tile(at) {
                    Some(at)
                } else {
                    None
                };
                if let Some(destination) = destination {
                    return Ok(AttackSearch {
                        detour: cost > detour_limit,
                        ..AttackSearch::to(Some(destination), true)
                    });
                }
                if !unit.kind.is_naval() {
                    occupied.push(((x - origin.x) as i16, (y - origin.y) as i16));
                }
            }
            expanded += 1;
            if search_full(expanded) {
                capped = true;
                break;
            }
            // An own gate opens for the attacker, as it does for his route.
            let buildings = self.blocked_round(unit.player, tile);
            for (dx, dy) in NEIGHBOURS {
                let next = TileCoord::new(x + dx, y + dy);
                let next_cost = cost + if dx == 0 || dy == 0 { 1024 } else { 1448 };
                if reached.get(next) <= next_cost
                    || buildings & step_mask(dx, dy) != 0
                    || !self
                        .unit_step_clear(unit.kind, tile, next)
                        .map_err(GameWorldError::Environment)?
                {
                    continue;
                }
                // Count inserted entries as well as expansions, including stale
                // heap entries, so the retained memory has a fixed ceiling.
                if search_full(reached.len()) || search_full(frontier.len()) {
                    capped = true;
                    break 'search;
                }
                let at = WorldPosition::from_tile_center(next)
                    .map_err(|_| GameWorldError::InvalidPosition)?;
                reached.insert(next, next_cost);
                area = sealed::include(area, next);
                frontier.push(next, next_cost, next_cost + estimate(at));
            }
        }
        if capped {
            let ground = || self.combat.ground.seal(origin, range, area);
            if !unit.kind.is_naval() && (met_range || melee.is_some()) {
                *crowd = Some(Crowd::new(ground(), unit.kind, *goal, min, occupied));
            }
            let sealed = (!met_range && melee.is_none() && !unit.kind.is_naval()).then(ground);
            return self.far_search(&unit, goal, min, range, sealed);
        }
        // The whole reachable ground round the attacker was searched and no
        // tile of it is in range: a proof, unlike a capped search (#1524
        // rule 3). It read the same things a sealed far answer reads, so it
        // is kept the same way until one of them changes.
        Ok(AttackSearch {
            sealed: (!met_range && !unit.kind.is_naval())
                .then(|| self.combat.ground.seal(origin, range, area)),
            ..AttackSearch::none()
        })
    }

    /// Firing tile for a target: the nearest eligible tile
    /// to the goal that is in range, canonical order (distance, y, x). Within
    /// `REGION_PROOF_TILES` a short search of the attacker's region layer (its
    /// gates included) also looks for a way to the tile; farther away the walk itself plans legs
    /// as it goes, like any far move order, and a hopeless chase ends at the
    /// next repath. Work per call is bounded by the candidate window and the
    /// abstract-node cap, never by the distance.
    pub(super) fn firing_area_destination(
        &self,
        unit: &GameUnit,
        goal: &Goal,
        min: i64,
        range: i64,
        mode: FiringArea,
    ) -> Result<Option<WorldPosition>, GameWorldError> {
        let origin = unit.position.tile_floor();
        let kind = unit.kind;
        let centre = goal.centre().tile_floor();
        let reach = i32::try_from(range / MELEE_RANGE_SUBUNITS).unwrap_or(0) + 2;
        let span = match goal {
            Goal::Unit(_, _) => 0,
            Goal::Building(rect) => rect.width().max(rect.height()),
        };
        let radius = reach + span;
        let near = (i64::from(origin.x) - i64::from(centre.x))
            .abs()
            .max((i64::from(origin.y) - i64::from(centre.y)).abs())
            <= REGION_PROOF_TILES;
        let acquiring = mode == FiringArea::Acquisition;
        let bucket = aoe_map::LandBucket::for_radius(kind.collision_radius()).filter(|_| {
            !kind.is_naval()
                && (if acquiring {
                    self.has_route_navigation()
                } else {
                    near
                })
        });
        // The search is a short one: a whole land read at once took 0.9 s of
        // one step (#2434). An attacker under orders sets out on an open
        // answer when no firing tile has a proved way, and its route is proved
        // in slices like any other; a soldier at rest leaves a foe alone who
        // is only near over a long way round.
        let way = |tile| {
            let answer = bucket.and_then(|bucket| {
                self.land_reachable_bounded(unit.player, bucket, origin, tile)
                    .ok()
            });
            match answer {
                Some(RegionReachability::Unknown) if acquiring => RegionReachability::Unreachable,
                Some(answer) => answer,
                None => RegionReachability::Connected,
            }
        };
        let walkable = |tile| way(tile).is_reachable();
        if acquiring && self.area_refused(unit, goal, (min, range), walkable) {
            return Ok(None);
        }
        let mut candidates = Vec::new();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let tile = TileCoord::new(centre.x + dx, centre.y + dy);
                // The window may cross the west or north map edge, where a
                // tile has no centre; such a tile is simply no candidate.
                let Ok(at) = WorldPosition::from_tile_center(tile) else {
                    continue;
                };
                let distance = goal.distance_squared(at);
                if distance <= range * range && distance >= min * min {
                    candidates.push((distance, tile.y, tile.x, at));
                }
            }
        }
        candidates.sort_unstable_by_key(|&(distance, y, x, _)| (distance, y, x));
        let mut refused = Vec::new();
        let answer = pick_firing_tile(
            candidates,
            (bucket.is_some(), mode),
            |tile| {
                Ok(!self.economy.blocked_tiles.contains(&tile)
                    && self
                        .unit_step_clear(kind, tile, tile)
                        .map_err(GameWorldError::Environment)?)
            },
            |from, to| {
                Ok(self.unit_step_clear(kind, from, to).unwrap_or(false)
                    && self.unit_step_clear(kind, to, from).unwrap_or(false))
            },
            |at| !acquiring || self.interaction_point_free(unit.id, at),
            way,
            &mut refused,
        )?;
        if acquiring && !refused.is_empty() {
            let corner = |by: i32| TileCoord::new(centre.x + by, centre.y + by);
            let window = TileRect::new(corner(-radius), corner(radius));
            self.keep_refused(unit, goal, (min, range), refused, window);
        }
        Ok(answer)
    }
}

mod firing;
use firing::pick_firing_tile;
mod breach;
mod prefetch;
mod refused;
mod sealed;
#[cfg(test)]
mod tests;

//! Technologies get cheaper as nearby players research them. The ten players
//! whose complete Town Center is nearest to the researcher each take 6% off a
//! technology they already have, so ten of ten takes 60%. The neighbour lists
//! and the non-zero discounts are cached in `DiffusionCache`. They are
//! recomputed once per tick, and only after an event that can change them. A
//! Town Center completes, or falls or changes owner: the neighbour lists and
//! the discounts are rebuilt. A research completes: only the discounts are.
use super::{GameWorld, Tech};
use crate::{BuildingKind, Stockpile};
use aoe_core::{PlayerId, TileCoord};
use std::collections::BTreeMap;

/// Players counted around a researcher.
pub const DIFFUSION_NEIGHBOURS: usize = 10;
/// Percent off per neighbour that has the technology: 60% spread over ten.
pub const DIFFUSION_PERCENT_PER_NEIGHBOUR: u8 = 6;

/// `base` less `percent`, rounding each resource down.
pub fn diffused_price(base: Stockpile, percent: u8) -> Stockpile {
    let keep = 100_u64 - u64::from(percent.min(100));
    let scale = |value: u32| (u64::from(value) * keep / 100) as u32;
    Stockpile {
        food: scale(base.food),
        wood: scale(base.wood),
        gold: scale(base.gold),
        stone: scale(base.stone),
    }
}

/// Derived diffusion state. A new world starts dirty: nothing is computed yet.
#[derive(Debug)]
pub(crate) struct DiffusionCache {
    /// A Town Center completed, fell or changed owner since the last recompute,
    /// so the neighbour lists must be rebuilt (and the discounts with them).
    pub(crate) neighbours_dirty: bool,
    /// A technology was gained since the last recompute, so the discounts must
    /// be rebuilt. Set on its own by a research completion.
    pub(crate) discounts_dirty: bool,
    /// The nearest players of each player with a complete Town Center, nearest first.
    neighbours: BTreeMap<PlayerId, Vec<PlayerId>>,
    /// Non-zero discounts per player, ascending by tech.
    discounts: BTreeMap<PlayerId, Vec<(Tech, u8)>>,
    /// Neighbour recomputes so far. Tests read it to prove that research does
    /// not rebuild the neighbour lists.
    #[cfg(test)]
    pub(crate) neighbour_recomputes: u64,
    /// Discount recomputes so far. Tests read it to prove that reads do not recompute.
    #[cfg(test)]
    pub(crate) discount_recomputes: u64,
}

impl Default for DiffusionCache {
    fn default() -> Self {
        Self {
            neighbours_dirty: true,
            discounts_dirty: true,
            neighbours: BTreeMap::new(),
            discounts: BTreeMap::new(),
            #[cfg(test)]
            neighbour_recomputes: 0,
            #[cfg(test)]
            discount_recomputes: 0,
        }
    }
}

/// A player's position: the first complete Town Center. Foundations do not count.
fn first_town_center(world: &GameWorld, player: PlayerId) -> Option<TileCoord> {
    world
        .player_buildings_of(player, BuildingKind::TownCenter)
        .find(|building| building.is_complete())
        .map(|building| building.footprint.min)
}

fn distance_squared(a: TileCoord, b: TileCoord) -> u64 {
    let x = u64::from(a.x.abs_diff(b.x));
    let y = u64::from(a.y.abs_diff(b.y));
    x * x + y * y
}

impl GameWorld {
    /// Recompute what an event dirtied. The neighbour lists are rebuilt only
    /// after a Town Center event; the discounts after either kind. The tick
    /// calls this once after its phases, and orders call it before they read
    /// the cache. Reads never recompute.
    pub(crate) fn refresh_diffusion(&mut self) {
        if self.economy.diffusion.neighbours_dirty {
            self.recompute_neighbours();
        }
        if self.economy.diffusion.neighbours_dirty || self.economy.diffusion.discounts_dirty {
            self.recompute_discounts();
        }
        let cache = &mut self.economy.diffusion;
        cache.neighbours_dirty = false;
        cache.discounts_dirty = false;
    }

    /// Rebuild every player's nearest-first neighbour list from the complete
    /// Town Centers. An all-pairs sort, so it runs only on Town Center events.
    fn recompute_neighbours(&mut self) {
        let origins: BTreeMap<PlayerId, TileCoord> = self
            .economy
            .players
            .keys()
            .filter_map(|&player| first_town_center(self, player).map(|at| (player, at)))
            .collect();
        let mut neighbours = BTreeMap::new();
        for (&player, &origin) in &origins {
            let mut near: Vec<(u64, PlayerId)> = origins
                .iter()
                .filter(|&(&other, _)| other != player)
                .map(|(&other, &at)| (distance_squared(origin, at), other))
                .collect();
            near.sort_unstable();
            // The rule itself, not a work limit: the ten nearest players count.
            let near: Vec<PlayerId> = near
                .into_iter()
                .zip(0..DIFFUSION_NEIGHBOURS)
                .map(|((_, other), _)| other)
                .collect();
            neighbours.insert(player, near);
        }
        let cache = &mut self.economy.diffusion;
        cache.neighbours = neighbours;
        #[cfg(test)]
        {
            cache.neighbour_recomputes += 1;
        }
    }

    /// Rebuild every player's non-zero discounts from the cached neighbour lists
    /// and the neighbours' current technologies.
    fn recompute_discounts(&mut self) {
        let mut discounts = BTreeMap::new();
        for (&player, near) in &self.economy.diffusion.neighbours {
            let union = near
                .iter()
                .filter_map(|other| self.economy.players.get(other))
                .fold(0_u128, |mask, state| mask | state.researched);
            // Only public codes are shared between seats. A neighbour may
            // have completed the same native research in a different slot.
            let mut candidates = union;
            if union >> Tech::ALL.len() != 0 {
                candidates |= self
                    .research_rules(player)
                    .imported_technologies()
                    .fold(0, |mask, (tech, _)| mask | tech.bit());
            }
            let entries: Vec<_> = (0..Tech::CODE_COUNT as u8)
                .filter(|code| candidates & (1_u128 << code) != 0)
                .filter_map(Tech::from_code)
                .filter_map(|tech| {
                    let percent = self.research_diffusion_percent(player, tech);
                    (percent > 0).then_some((tech, percent))
                })
                .collect();
            if !entries.is_empty() {
                discounts.insert(player, entries);
            }
        }
        let cache = &mut self.economy.diffusion;
        cache.discounts = discounts;
        #[cfg(test)]
        {
            cache.discount_recomputes += 1;
        }
    }

    /// Refresh the table and pass `value` through (used where a load ends).
    pub(crate) fn refreshed_diffusion<T>(&mut self, value: T) -> T {
        self.refresh_diffusion();
        value
    }

    /// The players whose complete Town Centers are nearest `player`'s, nearest
    /// first, ties by player id. Empty when `player` has no complete Town Center.
    pub(crate) fn nearest_town_players(&self, player: PlayerId) -> &[PlayerId] {
        match self.economy.diffusion.neighbours.get(&player) {
            Some(near) => near,
            None => &[],
        }
    }

    /// Percent off `tech` for a new research order by `player`. Reads the
    /// cache: `refresh_diffusion` must have run since the last event.
    pub fn research_diffusion_percent(&self, player: PlayerId, tech: Tech) -> u8 {
        let native = if tech.is_imported() {
            let Some(row) = self.research_rules(player).imported_research(tech) else {
                return 0;
            };
            Some(row.native_id)
        } else {
            None
        };
        let count = self
            .nearest_town_players(player)
            .iter()
            .filter(|&&other| match native {
                None => self.has_researched(other, tech),
                Some(id) => self
                    .research_rules(other)
                    .imported_technologies()
                    .any(|(slot, row)| row.native_id == id && self.has_researched(other, slot)),
            })
            .count();
        (count as u8) * DIFFUSION_PERCENT_PER_NEIGHBOUR
    }

    /// Every non-zero discount `player` currently gets, ascending by tech.
    /// A copy of the cached entries; no neighbour search.
    pub fn research_diffusion_discounts(&self, player: PlayerId) -> Vec<(Tech, u8)> {
        self.economy
            .diffusion
            .discounts
            .get(&player)
            .cloned()
            .unwrap_or_default()
    }
}

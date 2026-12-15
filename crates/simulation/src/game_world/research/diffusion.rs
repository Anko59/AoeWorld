//! Technologies get cheaper as nearby players research them. The ten players
//! whose complete Town Center is nearest to the researcher each take 6% off a
//! technology they already have, so ten of ten takes 60%. The neighbour lists
//! and the non-zero discounts are cached in `DiffusionCache`. They are
//! recomputed once per tick, and only after an event that can change them: a
//! research completes, a Town Center completes, or a Town Center falls or
//! changes owner.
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
    /// An event that can change a neighbour list or a discount has happened
    /// since the last recompute.
    pub(crate) dirty: bool,
    /// The nearest players of each player with a complete Town Center, nearest first.
    neighbours: BTreeMap<PlayerId, Vec<PlayerId>>,
    /// Non-zero discounts per player, ascending by tech.
    discounts: BTreeMap<PlayerId, Vec<(Tech, u8)>>,
    /// Recomputes so far. Tests read it to prove that reads do not recompute.
    #[cfg(test)]
    pub(crate) recomputes: u64,
}

impl Default for DiffusionCache {
    fn default() -> Self {
        Self {
            dirty: true,
            neighbours: BTreeMap::new(),
            discounts: BTreeMap::new(),
            #[cfg(test)]
            recomputes: 0,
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
    /// Recompute the neighbour lists and discounts when an event dirtied them.
    /// The tick calls this once after its phases, and orders call it before
    /// they read the cache. Reads never recompute.
    pub(crate) fn refresh_diffusion(&mut self) {
        if !self.economy.diffusion.dirty {
            return;
        }
        let origins: BTreeMap<PlayerId, TileCoord> = self
            .economy
            .players
            .keys()
            .filter_map(|&player| first_town_center(self, player).map(|at| (player, at)))
            .collect();
        let mut neighbours = BTreeMap::new();
        let mut discounts = BTreeMap::new();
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
            let union = near
                .iter()
                .filter_map(|other| self.economy.players.get(other))
                .fold(0_u128, |mask, state| mask | state.researched);
            let entries: Vec<(Tech, u8)> = (0..127_u8)
                .filter(|code| union & (1_u128 << code) != 0)
                .filter_map(Tech::from_code)
                .filter_map(|tech| {
                    let count = near
                        .iter()
                        .filter(|&&other| self.has_researched(other, tech))
                        .count();
                    (count > 0).then_some((tech, count as u8 * DIFFUSION_PERCENT_PER_NEIGHBOUR))
                })
                .collect();
            if !entries.is_empty() {
                discounts.insert(player, entries);
            }
            neighbours.insert(player, near);
        }
        let cache = &mut self.economy.diffusion;
        cache.neighbours = neighbours;
        cache.discounts = discounts;
        cache.dirty = false;
        #[cfg(test)]
        {
            cache.recomputes += 1;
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
        let count = self
            .nearest_town_players(player)
            .iter()
            .filter(|&&other| self.has_researched(other, tech))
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

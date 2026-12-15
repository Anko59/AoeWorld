//! Technologies get cheaper as nearby players research them. The ten players
//! whose first Town Center is nearest to the researcher each take 6% off a
//! technology they already have, so ten of ten takes 60%. Derived at order
//! time and for the viewer's own report; nothing here is stored.
use super::{GameWorld, Tech};
use crate::{BuildingKind, Stockpile};
use aoe_core::{PlayerId, TileCoord};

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

fn first_town_center(world: &GameWorld, player: PlayerId) -> Option<TileCoord> {
    world
        .player_buildings_of(player, BuildingKind::TownCenter)
        .next()
        .map(|building| building.footprint.min)
}

fn distance_squared(a: TileCoord, b: TileCoord) -> u64 {
    let x = u64::from(a.x.abs_diff(b.x));
    let y = u64::from(a.y.abs_diff(b.y));
    x * x + y * y
}

impl GameWorld {
    /// The players nearest to `player`'s first Town Center, nearest first,
    /// ties by player id. Players without a Town Center are skipped; an empty
    /// list means `player` has no Town Center to measure from.
    pub(crate) fn nearest_town_players(&self, player: PlayerId) -> Vec<PlayerId> {
        let Some(origin) = first_town_center(self, player) else {
            return Vec::new();
        };
        let mut near: Vec<(u64, PlayerId)> = self
            .economy
            .players
            .keys()
            .filter(|&&other| other != player)
            .filter_map(|&other| {
                first_town_center(self, other).map(|at| (distance_squared(origin, at), other))
            })
            .collect();
        near.sort_unstable();
        // The rule itself, not a work limit: the ten nearest players count.
        near.into_iter()
            .zip(0..DIFFUSION_NEIGHBOURS)
            .map(|((_, other), _)| other)
            .collect()
    }

    /// Percent off `tech` for a new research order by `player`.
    pub fn research_diffusion_percent(&self, player: PlayerId, tech: Tech) -> u8 {
        let count = self
            .nearest_town_players(player)
            .into_iter()
            .filter(|&other| self.has_researched(other, tech))
            .count();
        (count as u8) * DIFFUSION_PERCENT_PER_NEIGHBOUR
    }

    /// Every non-zero discount `player` currently gets, ascending by tech.
    pub fn research_diffusion_discounts(&self, player: PlayerId) -> Vec<(Tech, u8)> {
        let near = self.nearest_town_players(player);
        let union = near
            .iter()
            .filter_map(|other| self.economy.players.get(other))
            .fold(0_u128, |mask, state| mask | state.researched);
        (0..127_u8)
            .filter(|code| union & (1_u128 << code) != 0)
            .filter_map(Tech::from_code)
            .filter_map(|tech| {
                let count = near
                    .iter()
                    .filter(|&&other| self.has_researched(other, tech))
                    .count();
                (count > 0).then_some((tech, count as u8 * DIFFUSION_PERCENT_PER_NEIGHBOUR))
            })
            .collect()
    }
}

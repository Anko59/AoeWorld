//! FARM produces food independently of the farmer's work rate. Accrue lazily
//! on harvest attempts, including time spent carrying or without a farmer.
use crate::{BuildingKind, GameWorld};
use aoe_core::{EntityId, PlayerId};
use serde::{Deserialize, Serialize};

const CREDITS_PER_FOOD_PER_HZ: u64 = 1_000_000;

fn storage_credits(remaining: u16, threshold: u64) -> u64 {
    u64::from(remaining.min(super::FARM_STORAGE_CAPACITY)) * threshold
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct FarmProgress {
    credits: u64,
    last_tick: u64,
}

impl FarmProgress {
    pub(crate) fn valid_at(self, tick: u64, tick_hz: u32, remaining: u16) -> bool {
        let threshold = u64::from(tick_hz) * CREDITS_PER_FOOD_PER_HZ;
        self.last_tick <= tick && self.credits <= storage_credits(remaining, threshold)
    }

    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        self.credits = at(self.credits);
        self.last_tick = at(self.last_tick);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FarmProduction {
    pub(crate) progress: FarmProgress,
    rate: u64,
}

impl FarmProduction {
    fn ready_credits(&self, tick: u64, remaining: u16, threshold: u64) -> u64 {
        let elapsed = tick.saturating_sub(self.progress.last_tick);
        self.progress
            .credits
            .saturating_add(elapsed.saturating_mul(self.rate))
            .min(storage_credits(remaining, threshold))
    }

    pub(crate) fn update_hash(&self, hash: &mut blake3::Hasher) {
        hash.update(&self.progress.credits.to_le_bytes());
        hash.update(&self.progress.last_tick.to_le_bytes());
    }
}

impl GameWorld {
    pub(crate) fn reset_farm_production(&mut self, farm: EntityId, player: PlayerId) {
        self.economy
            .gatherers
            .wake_target(super::super::WorkTarget::Farm(farm));
        let factor = self.civilisation_rules(player).map_or(
            10_000,
            crate::civilisation::CivilisationRules::farm_production_factor,
        );
        self.economy.farm_production.insert(
            farm,
            FarmProduction {
                progress: FarmProgress {
                    credits: 0,
                    last_tick: self.tick.0,
                },
                rate: u64::from(super::FARM_PRODUCTION_HUNDREDTHS) * u64::from(factor),
            },
        );
    }

    pub(crate) fn farm_food_ready(&self, farm: EntityId) -> Option<u16> {
        let building = self.building(farm).filter(|b| b.is_complete())?;
        let remaining = building.food_remaining?;
        if building.kind == BuildingKind::FishTrap || remaining == 0 {
            return Some(remaining);
        }
        let production = self.economy.farm_production.get(&farm)?;
        let threshold = u64::from(self.config.tick_hz) * CREDITS_PER_FOOD_PER_HZ;
        Some((production.ready_credits(self.tick.0, remaining, threshold) / threshold) as u16)
    }

    /// Take one produced food; None means not yet produced or no live farm.
    pub(crate) fn deplete_farm(&mut self, farm: EntityId) -> Option<u16> {
        let building = self.building(farm).filter(|b| b.is_complete())?;
        let (trap, remaining) = (
            building.kind == BuildingKind::FishTrap,
            building.food_remaining?,
        );
        if remaining == 0 {
            return None;
        }
        if trap {
            // Fish Traps hold their food ready: the ship's own rate limits the catch.
            let food = self.building_mut(farm)?.food_remaining.as_mut()?;
            *food -= 1;
            return Some(*food);
        }
        let threshold = u64::from(self.config.tick_hz) * CREDITS_PER_FOOD_PER_HZ;
        let production = self.economy.farm_production.get_mut(&farm)?;
        production.progress.credits = production.ready_credits(self.tick.0, remaining, threshold);
        production.progress.last_tick = self.tick.0;
        if production.progress.credits < threshold {
            return None;
        }
        production.progress.credits -= threshold;
        let food = self.building_mut(farm)?.food_remaining.as_mut()?;
        *food -= 1;
        Some(*food)
    }
}

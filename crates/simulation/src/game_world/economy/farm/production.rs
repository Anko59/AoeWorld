//! FARM produces food independently of the farmer's work rate. Accrue lazily
//! on harvest attempts, including time spent carrying or without a farmer.
use crate::{BuildingKind, GameWorld};
use aoe_core::{EntityId, PlayerId};
use serde::{Deserialize, Serialize};

const CREDITS_PER_FOOD_PER_HZ: u64 = 1_000_000;

fn storage_credits(remaining: u16, store: u16, threshold: u64) -> u64 {
    u64::from(remaining.min(store)) * threshold
}

/// The store a visit for `load` food draws on. A farmer who carries more than
/// the store holds still fills up in one visit.
fn visit_store(load: u16) -> u16 {
    load.max(super::FARM_STORAGE_CAPACITY)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct FarmProgress {
    credits: u64,
    last_tick: u64,
}

impl FarmProgress {
    pub(crate) fn valid_at(self, tick: u64, tick_hz: u32, remaining: u16) -> bool {
        let threshold = u64::from(tick_hz) * CREDITS_PER_FOOD_PER_HZ;
        // A visit leaves under one piece, or under the store it came for, so
        // the ordinary store still bounds what stays.
        let full = storage_credits(remaining, visit_store(0), threshold);
        self.last_tick <= tick && self.credits <= full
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
    fn ready_credits(&self, tick: u64, remaining: u16, store: u16, threshold: u64) -> u64 {
        let elapsed = tick.saturating_sub(self.progress.last_tick);
        self.progress
            .credits
            .saturating_add(elapsed.saturating_mul(self.rate))
            .min(storage_credits(remaining, store, threshold))
    }

    pub(in crate::game_world) fn update_hash(
        &self,
        hash: &mut crate::game_world::hash::Stream<'_>,
    ) {
        hash.update(&self.progress.credits.to_le_bytes());
        hash.update(&self.progress.last_tick.to_le_bytes());
    }
}

impl GameWorld {
    fn farm_rate(&self, player: PlayerId) -> u64 {
        let factor = self.civilisation_rules(player).map_or(
            10_000,
            crate::civilisation::CivilisationRules::farm_production_factor,
        );
        let age = self
            .player_economy(player)
            .map_or(crate::Age::Dark, |p| p.age);
        u64::from(super::FARM_PRODUCTION_HUNDREDTHS[age as usize]) * u64::from(factor)
    }

    /// Bank the crop grown under the former owner, including fractional
    /// food. A save stores the credits and reconstructs the rate from the owner.
    pub(in crate::game_world) fn transfer_farm(&mut self, farm: EntityId, to: PlayerId) {
        let rate = self.farm_rate(to);
        let Some(remaining) = self
            .economy
            .buildings
            .get(&farm)
            .and_then(|b| b.food_remaining)
        else {
            return;
        };
        if let Some(field) = self.economy.farm_production.get_mut(&farm)
            && field.rate != rate
        {
            let threshold = u64::from(self.config.tick_hz) * CREDITS_PER_FOOD_PER_HZ;
            field.progress = FarmProgress {
                credits: field.ready_credits(self.tick.0, remaining, visit_store(0), threshold),
                last_tick: self.tick.0,
            };
            field.rate = rate;
            self.economy
                .gatherers
                .wake_target(super::super::WorkTarget::Farm(farm));
        }
    }

    /// The owner's new age changes what its fields grow from now on.
    pub(in crate::game_world) fn refresh_farm_rates(&mut self, player: PlayerId) {
        for id in self.player_building_ids(player) {
            self.transfer_farm(id, player);
        }
    }

    pub(crate) fn reset_farm_production(&mut self, farm: EntityId, player: PlayerId) {
        self.economy
            .gatherers
            .wake_target(super::super::WorkTarget::Farm(farm));
        self.economy.farm_production.insert(
            farm,
            FarmProduction {
                progress: FarmProgress {
                    credits: 0,
                    last_tick: self.tick.0,
                },
                rate: self.farm_rate(player),
            },
        );
    }

    /// The food a visit for a load of `load` finds.
    pub(crate) fn farm_food_ready(&self, farm: EntityId, load: u16) -> Option<u16> {
        let building = self.building(farm).filter(|b| b.is_complete())?;
        let remaining = building.food_remaining?;
        if building.kind == BuildingKind::FishTrap || remaining == 0 {
            return Some(remaining);
        }
        let production = self.economy.farm_production.get(&farm)?;
        let threshold = u64::from(self.config.tick_hz) * CREDITS_PER_FOOD_PER_HZ;
        let store = visit_store(load);
        let ready = production.ready_credits(self.tick.0, remaining, store, threshold);
        Some((ready / threshold) as u16)
    }

    /// Whether a complete field can give all the food it has left within so
    /// many seconds: what lies ready on it and what it grows until then.
    pub(crate) fn farm_ends_within(&self, farm: EntityId, seconds: u64) -> bool {
        let field = self.economy.buildings.get(&farm);
        let field = field.filter(|b| b.is_complete() && b.kind == BuildingKind::Farm);
        let Some(left) = field.and_then(|b| b.food_remaining) else {
            return false;
        };
        self.economy
            .farm_production
            .get(&farm)
            .is_some_and(|growth| {
                let hz = u64::from(self.config.tick_hz);
                let threshold = hz * CREDITS_PER_FOOD_PER_HZ;
                let ready = growth.ready_credits(self.tick.0, left, visit_store(0), threshold);
                u64::from(left) * threshold <= ready + growth.rate * hz * seconds
            })
    }

    /// Deliver up to a load of ready food from one plot in one visit.
    /// No time passes between pieces of the same load, so a single
    /// accrual also keeps the exact sub-unit production remainder.
    pub(crate) fn deplete_farm(&mut self, farm: EntityId, requested: u16) -> Option<(u16, u16)> {
        let building = self
            .economy
            .buildings
            .get(&farm)
            .filter(|b| b.is_complete())?;
        let remaining = building.food_remaining?;
        if requested == 0 || remaining == 0 {
            return None;
        }
        let taken = if building.kind == BuildingKind::FishTrap {
            requested.min(remaining)
        } else {
            let threshold = u64::from(self.config.tick_hz) * CREDITS_PER_FOOD_PER_HZ;
            let production = self.economy.farm_production.get_mut(&farm)?;
            let store = visit_store(requested);
            let ready = production.ready_credits(self.tick.0, remaining, store, threshold);
            let take = requested.min((ready / threshold) as u16);
            production.progress = FarmProgress {
                credits: ready - u64::from(take) * threshold,
                last_tick: self.tick.0,
            };
            take
        };
        if taken == 0 {
            return None;
        }
        let food = self.building_mut(farm)?.food_remaining.as_mut()?;
        *food -= taken;
        Some((taken, *food))
    }
}

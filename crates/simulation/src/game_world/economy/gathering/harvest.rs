//! Separate the cargo the worker gets from the stock drawn from its source.
use super::*;
use crate::civilisation::GatherSource;
use serde::{Deserialize, Serialize};

const BASE: u32 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub(crate) struct HarvestProgress {
    factor: u32,
    remainder: u32,
}

impl HarvestProgress {
    pub(crate) fn valid(self) -> bool {
        (BASE + 1..=10 * BASE).contains(&self.factor) && self.remainder < self.factor
    }

    pub(crate) fn update_hash(self, hash: &mut blake3::Hasher) {
        hash.update(&self.factor.to_le_bytes());
        hash.update(&self.remainder.to_le_bytes());
    }
}

impl GatherTask {
    pub(crate) fn gather_source(&self, unit: UnitKind) -> GatherSource {
        if unit == UnitKind::FishingShip {
            GatherSource::FishingShip
        } else if self.fish.is_some() {
            GatherSource::ShoreFish
        } else if self.farm.is_some() {
            GatherSource::Farm
        } else if self
            .carcass_kind
            .is_some_and(crate::AnimalKind::is_herdable)
        {
            GatherSource::Herd
        } else if self.animal.is_some() || self.carcass_kind.is_some() {
            GatherSource::Hunt
        } else {
            GatherSource::Resource(self.kind)
        }
    }
}

impl GameWorld {
    pub(super) fn harvest_task(
        &mut self,
        player: PlayerId,
        unit: UnitKind,
        task: &GatherTask,
        remaining: u16,
        load: u16,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> Option<(u16, u16)> {
        self.harvest(
            player,
            task.gather_source(unit),
            task.target(),
            remaining,
            load,
            sink,
        )
    }

    /// The conservation remainder is shared by the player's workers on this
    /// source type. It only advances after the resource transaction succeeds.
    pub(super) fn harvest(
        &mut self,
        player: PlayerId,
        source: GatherSource,
        target: WorkTarget,
        remaining: u16,
        load: u16,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> Option<(u16, u16)> {
        let factor = self.civilisation_gather_yield(player, source);
        if factor == BASE {
            return self.take_harvest(target, remaining, load, sink);
        }
        let stock = match target {
            WorkTarget::Farm(farm) => self.farm_food_ready(farm, load)?,
            _ => remaining,
        };
        if stock == 0 {
            return None;
        }
        let key = (player, source.index() as u8);
        let divisor = u64::from(factor);
        let numerator = u64::from(BASE);
        let previous = self
            .economy
            .harvest_progress
            .get(&key)
            .map_or(0, |previous| {
                u64::from(previous.remainder) * divisor / u64::from(previous.factor)
            });
        // End the trip at the first piece of cargo that uses the last available
        // unit of stock. This also handles a short final load or a partly grown farm.
        let limit = (u64::from(stock) * divisor - previous).div_ceil(numerator);
        let cargo = u64::from(load).min(limit);
        let total = previous + cargo * numerator;
        let taken = (total / divisor) as u16;
        let left = if taken == 0 {
            remaining
        } else {
            let (removed, left) = self.take_harvest(target, remaining, taken, sink)?;
            debug_assert_eq!(removed, taken);
            left
        };
        self.economy.harvest_progress.insert(
            key,
            HarvestProgress {
                factor,
                remainder: (total % divisor) as u32,
            },
        );
        Some((cargo as u16, left))
    }

    fn take_harvest(
        &mut self,
        target: WorkTarget,
        remaining: u16,
        load: u16,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) -> Option<(u16, u16)> {
        let (removed, left) = match target {
            // Gold never runs out: holding a gold mine is a permanent income
            // worth fighting for (owner, 2026-12-15). Its stock stays as it is.
            WorkTarget::Node(node) if self.resource_kind_of(node) == Some(ResourceKind::Gold) => {
                (load.min(remaining), remaining)
            }
            WorkTarget::Node(node) => {
                let mutation = self.prepare_resource_depletion(node, load).ok()?;
                if !sink(&mutation) {
                    return None;
                }
                let spent = mutation.commit();
                if spent.removed > 0 {
                    self.economy.depletions.push(spent);
                }
                (spent.removed, spent.remaining)
            }
            WorkTarget::Animal(animal) => {
                debug_assert_eq!(load, 1);
                (1, self.deplete_carcass(animal)?)
            }
            WorkTarget::Farm(farm) => self.deplete_farm(farm, load)?,
        };
        debug_assert!(left <= remaining);
        Some((removed, left))
    }
}

//! Native age and research modifiers for the prices paid on new orders.
use super::{Age, BuildingKind, NativeStatChange, Stockpile, Tech, UnitKind};
use aoe_core::ResourceKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum PriceTarget {
    Unit(UnitKind),
    Building(BuildingKind),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NativePriceEffect {
    pub tech: Tech,
    /// A whole-price multiplier applies to all four resources.
    pub resource: Option<ResourceKind>,
    pub change: NativeStatChange,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct NativePrices {
    pub(super) by_target: BTreeMap<PriceTarget, Vec<NativePriceEffect>>,
    pub(super) research_cost_factors: Option<[u32; 4]>,
}

/// Shared price projection for authoritative orders and clients planning them.
pub fn unit_production_price(
    prices: Option<&NativePrices>,
    kind: UnitKind,
    researched: u128,
    base: Stockpile,
) -> Stockpile {
    let target = PriceTarget::Unit(kind);
    let mut price = prices.map_or(base, |prices| prices.price(target, researched, base));
    // Keep the stock Shipwright rule for recipes without a native wood effect.
    if kind.is_naval()
        && researched & Tech::Shipwright.bit() != 0
        && !prices.is_some_and(|prices| prices.has_shipwright_wood_effect(target))
    {
        price.wood = (u64::from(price.wood) * 4 / 5) as u32;
    }
    price
}

impl NativePrices {
    /// Price paid when ordering research, based on the seat's completed age.
    pub fn research_price(&self, tech: Tech, researched: u128, base: Stockpile) -> Stockpile {
        let Some(factors) = self.research_cost_factors else {
            return base;
        };
        if matches!(tech, Tech::FeudalAge | Tech::CastleAge | Tech::ImperialAge) {
            return base;
        }
        let age = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .into_iter()
            .rposition(|age| researched & age.bit() != 0)
            .map_or(Age::Dark as usize, |index| index + 1);
        let factor = u64::from(factors[age]);
        let amount = |value| {
            let rounded = (u64::from(value) * factor + 5_000) / 10_000;
            u32::try_from(rounded).unwrap_or(u32::MAX)
        };
        Stockpile {
            food: amount(base.food),
            wood: amount(base.wood),
            gold: amount(base.gold),
            stone: amount(base.stone),
        }
    }

    fn has_shipwright_wood_effect(&self, target: PriceTarget) -> bool {
        self.by_target.get(&target).is_some_and(|effects| {
            effects.iter().any(|effect| {
                effect.tech == Tech::Shipwright
                    && matches!(effect.resource, None | Some(ResourceKind::Wood))
            })
        })
    }

    pub fn price(&self, target: PriceTarget, researched: u128, base: Stockpile) -> Stockpile {
        let Some(effects) = self.by_target.get(&target).filter(|_| researched != 0) else {
            return base;
        };
        let mut price = [base.food, base.wood, base.gold, base.stone].map(|n| i64::from(n) * 100);
        for effect in effects
            .iter()
            .filter(|effect| researched & effect.tech.bit() != 0)
        {
            if let Some(resource) = effect.resource {
                let amount = &mut price[resource as usize];
                *amount = apply(*amount, effect.change);
            } else {
                price = price.map(|amount| apply(amount, effect.change));
            }
        }
        let [food, wood, gold, stone] = price.map(|amount| ((amount + 50) / 100) as u32);
        Stockpile {
            food,
            wood,
            gold,
            stone,
        }
    }

    pub fn targets_for(&self, tech: Tech) -> impl Iterator<Item = PriceTarget> + '_ {
        self.by_target.iter().filter_map(move |(&target, effects)| {
            effects
                .iter()
                .any(|effect| effect.tech == tech)
                .then_some(target)
        })
    }

    pub(super) fn set(&mut self, target: PriceTarget, effects: Vec<NativePriceEffect>) {
        if !effects.is_empty() {
            self.by_target.insert(target, effects);
        }
    }

    pub(super) fn technologies(&self) -> u128 {
        let ages = if self.research_cost_factors.is_some() {
            Tech::FeudalAge.bit() | Tech::CastleAge.bit() | Tech::ImperialAge.bit()
        } else {
            0
        };
        self.by_target
            .values()
            .flatten()
            .fold(ages, |mask, effect| mask | effect.tech.bit())
    }

    pub(super) fn valid(&self) -> bool {
        self.by_target.values().all(|effects| {
            !effects.is_empty()
                && u16::try_from(effects.len()).is_ok()
                && effects.iter().all(NativePriceEffect::valid)
        })
    }
}

impl NativePriceEffect {
    pub(super) fn valid(&self) -> bool {
        match self.change {
            NativeStatChange::Multiply(factor) => factor >= 0,
            _ => self.resource.is_some(),
        }
    }
}

fn apply(centis: i64, change: NativeStatChange) -> i64 {
    let next = match change {
        NativeStatChange::Set(value) => i128::from(value),
        NativeStatChange::Add(value) => i128::from(centis) + i128::from(value),
        NativeStatChange::Multiply(factor) => i128::from(centis) * i128::from(factor) / 10_000,
    };
    next.clamp(0, i128::from(u32::MAX) * 100) as i64
}

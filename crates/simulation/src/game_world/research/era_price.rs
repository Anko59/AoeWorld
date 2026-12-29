//! The one rule for what a technology costs: the source's price times a fixed
//! multiplier of the age the technology belongs to. It does not grow with the
//! realm. `Catalogue::technology` applies it, after the civilisation's own
//! price bonus and before the civilisation's age factor and the neighbour
//! discount, so every bonus keeps its percent. Tables keep the source's numbers.
use super::{Age, Tech, TechEffect, TechRules};
use crate::Stockpile;

/// Castle Age technologies cost this many times the source's price.
const CASTLE_PRICE_FACTOR: u32 = 4;
/// Imperial Age technologies cost this many times the source's price.
const IMPERIAL_PRICE_FACTOR: u32 = 12;

impl TechRules {
    /// What the age makes of the listed price. Age advances keep theirs, and
    /// Spies is priced by its targets.
    pub fn price_factor(&self) -> u32 {
        if matches!(self.effect, TechEffect::AgeUp(_)) || self.tech == Tech::Spies {
            return 1;
        }
        match self.age {
            Age::Dark | Age::Feudal => 1,
            Age::Castle => CASTLE_PRICE_FACTOR,
            Age::Imperial => IMPERIAL_PRICE_FACTOR,
        }
    }

    pub(crate) fn priced(mut self) -> Self {
        let factor = self.price_factor();
        let Stockpile {
            food,
            wood,
            gold,
            stone,
        } = self.cost;
        self.cost = Stockpile {
            food: food.saturating_mul(factor),
            wood: wood.saturating_mul(factor),
            gold: gold.saturating_mul(factor),
            stone: stone.saturating_mul(factor),
        };
        self
    }
}

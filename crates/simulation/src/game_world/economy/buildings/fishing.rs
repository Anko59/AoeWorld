//! The Fish Trap.
//! DAT FTRAP 199 (SiegeEngineers/aoe2techtree, DE update 188329): 100 wood,
//! 250 HP, 40 s, armour 1/1. A Fishing Ship builds and works it; it holds a
//! limited food amount and collapses once spent. The DAT gives no food
//! amount: 715 is the long-standing AoE II value (docs/navy.md), held at
//! 40% here (owner: traps were easier to spam than farms).
use super::{BuildingRules, NO_UNITS, NONE, cost};
use crate::{Age, BuildingKind};

/// A trap holds this percent of its former food (owner: traps were easier
/// to spam than farms). Applies to the base trap and to civ overrides.
pub const FISH_TRAP_FOOD_PERCENT: u16 = 40;
/// The unscaled AoE II amount. Imported civilisation data uses this base.
pub const BASE_FISH_TRAP_FOOD: u16 = 715;

/// `amount` scaled by `FISH_TRAP_FOOD_PERCENT`, rounded to nearest.
pub(crate) const fn scaled_fish_trap_food(amount: u16) -> u16 {
    let scaled = (amount as u32 * FISH_TRAP_FOOD_PERCENT as u32 + 50) / 100;
    if scaled > u16::MAX as u32 {
        u16::MAX
    } else {
        scaled as u16
    }
}

pub(super) const FISH_TRAP: BuildingRules = BuildingRules {
    kind: BuildingKind::FishTrap,
    cost: cost(0, 100, 0, 0),
    build_seconds: 40,
    max_hp: 250,
    side: 2,
    depth: 2,
    los: 1,
    population_support: 0,
    accepts: NONE,
    trainable: NO_UNITS,
    requires: None,
    buildable: true,
    blocks: false,
    food: scaled_fish_trap_food(BASE_FISH_TRAP_FOOD),
    age: Age::Dark,
};

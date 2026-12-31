use crate::{GameWorld, PlayerEconomy};
use aoe_core::{PlayerId, food_spoiled_in_second};

const QUANTA_PER_SECOND: u64 = 1_000_000;
const QUANTA_PER_FOOD: u64 = 60 * QUANTA_PER_SECOND;

impl PlayerEconomy {
    pub(crate) fn clear_funded_shortage(&mut self) {
        self.upkeep_shortage &= self.stockpile.food == 0;
    }
}

impl GameWorld {
    /// Sets a realm's food store. A staged scenario stocks its armies with
    /// it, so that they are fed while they march.
    pub fn provision(&mut self, player: PlayerId, food: u32) {
        if let Some(state) = self.economy.players.get_mut(&player) {
            state.debit_stock().food = food;
        }
    }

    /// Fills the store of `player` with all the food that keeps, so that a
    /// staged army stays fed.
    pub fn fill_granary(&mut self, player: PlayerId) {
        let ten_minutes = self.food_upkeep(player).0.saturating_mul(10);
        self.provision(player, ten_minutes.max(aoe_core::FOOD_SPOIL_FLOOR));
    }

    /// The current food bill per game minute and whether the army is unsupplied.
    pub fn food_upkeep(&self, player: PlayerId) -> (u32, bool) {
        let Some(state) = self.economy.players.get(&player) else {
            return (0, false);
        };
        let rate = self.economy.upkeep_units.get(&player).copied().unwrap_or(0);
        (
            rate,
            rate > 0 && state.upkeep_shortage && state.stockpile.food == 0,
        )
    }

    pub(super) fn charge_food_upkeep(&mut self) {
        if self.economy.players.is_empty() {
            return;
        }
        let hz = u64::from(self.config.tick_hz);
        let phase = (self.tick.0 - 1) % hz;
        // Adjacent endpoints partition each second exactly at any tick rate.
        // Carry is stored in these clock-independent quanta across saves.
        let elapsed = (phase + 1) * QUANTA_PER_SECOND / hz - phase * QUANTA_PER_SECOND / hz;
        let second_ends = phase + 1 == hz;
        let mut paid_now = 0_u64;
        let mut spoiled_now = 0_u64;
        let mut newly_hungry = Vec::new();
        for (player, state) in &mut self.economy.players {
            let units = self.economy.upkeep_units.get(player).copied().unwrap_or(0);
            if second_ends {
                let spoiled = food_spoiled_in_second(state.stockpile.food, units, self.tick.0 / hz);
                if spoiled > 0 {
                    state.debit_stock().food -= spoiled;
                    spoiled_now += u64::from(spoiled);
                }
            }
            if units == 0 {
                state.upkeep_shortage = false;
                state.upkeep_hunger = 0;
                continue;
            }
            let due = u64::from(state.upkeep_remainder) + u64::from(units) * elapsed;
            let bill = (due / QUANTA_PER_FOOD) as u32;
            state.upkeep_remainder = (due % QUANTA_PER_FOOD) as u32;
            let food = state.stockpile.food;
            paid_now += u64::from(bill.min(food));
            // The unpaid part is never collected later; it makes soldiers
            // leave instead (`desertion.rs`).
            if bill > 0 {
                state.debit_stock().food = food.saturating_sub(bill);
            }
            state.upkeep_shortage = bill > food || (food == 0 && state.upkeep_shortage);
            let (hunger, first) = super::desertion::after_meal(
                state.upkeep_hunger,
                bill.min(food),
                bill.saturating_sub(food),
                state.stockpile.food,
                units,
            );
            state.upkeep_hunger = hunger;
            if first {
                newly_hungry.push(*player);
            }
        }
        self.economy.upkeep_food_paid += paid_now;
        self.economy.food_spoiled += spoiled_now;
        for player in newly_hungry {
            self.warn_of_hunger(player);
        }
        // Each realm has its own tick of the second, to spread the work.
        self.desert_hungry_soldiers(phase);
    }
}

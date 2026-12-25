//! What the seat may spend while old buildings cost it wood (#2586).
use super::{Context, Cost};
use aoe_sdk::BuildingKind;

impl Context<'_> {
    /// Wood kept for the coming bill of old buildings. Spent on something else
    /// it would leave them at half speed.
    fn wood_bill(&self) -> u32 {
        self.economy.as_ref().map_or(0, |e| {
            e.wood_upkeep_per_minute
                .saturating_mul(self.config.upkeep_wood_reserve_minutes)
        })
    }

    /// Whether the stock pays `cost`, and the wood bill too if it takes wood.
    pub fn can_afford(&self, cost: Cost) -> bool {
        let bill = if cost[1] > 0 { self.wood_bill() } else { 0 };
        self.covers([cost[0], cost[1].saturating_add(bill), cost[2], cost[3]])
    }

    /// As `can_afford`, for every order to raise `kind`. A Lumber Camp brings in
    /// the wood of the bill, and a realm without a Town Center has to get that
    /// one back first: these two do not wait.
    pub fn can_afford_building(&self, kind: BuildingKind) -> bool {
        let cost = self.building_price(kind);
        let center = BuildingKind::TownCenter;
        let lost = kind == center && self.count(center, true) == 0;
        if lost || kind == BuildingKind::LumberCamp {
            self.covers(cost)
        } else {
            self.can_afford(cost)
        }
    }

    /// Wood the seat neither sells nor gives away.
    pub fn market_wood_reserve(&self) -> u32 {
        self.config
            .market_wood_reserve
            .saturating_add(self.wood_bill())
    }

    fn covers(&self, cost: Cost) -> bool {
        let Some(e) = &self.economy else {
            return false;
        };
        let have = [e.food, e.wood, e.gold, e.stone];
        (0..4).all(|i| have[i] >= self.spent[i] && have[i] - self.spent[i] >= cost[i])
    }
}

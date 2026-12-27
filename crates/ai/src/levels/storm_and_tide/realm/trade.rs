//! The Market.
use super::super::{Ai, Ask, Turn};
use super::{Day, State};
use aoe_sdk::{Age, Building, BuildingKind as B, Economy, Order, TradeResource};

/// Up to this many Town Centers the Market buys the stone for the next.
const TOWNS_WITH_STONE: usize = 10;

impl Ai {
    pub(super) fn trade(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        state: &State,
        day: &Day<'_>,
    ) {
        let farmless = day.farmless;
        let towns = day.total(B::TownCenter);
        let castles = day.total(B::Castle);
        let Some(market) = buildings
            .iter()
            .find(|b| b.kind() == B::Market && b.complete())
        else {
            return;
        };
        if !self.due("market", turn.now, turn.hz) {
            return;
        }
        let s = eco.stockpile();
        let saving = state.saving;
        let prices = eco.market_prices();
        let building = market.id();
        let hungry = s.food < if saving { 850 } else { 200 };
        let spare = if farmless { 130 } else { 380 };
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        // Stone is for Town Centers first and Castles after them.
        let stones = castle && towns >= 3 && state.count >= 75 && castles < towns;
        let keep = if stones { 700 } else { 200 };
        let settling = castle && towns < TOWNS_WITH_STONE && s.stone < 100;
        let hewn = eco.state.recent_deliveries[1];
        let sell = |resource| Some(Order::MarketSell { building, resource });
        let buy = |resource| Some(Order::MarketBuy { building, resource });
        #[allow(clippy::if_same_then_else)] // each trade has its own reason, in order
        let order = if towns == 0 && s.stone < 100 {
            if s.wood > 400 && s.gold < 200 {
                sell(TradeResource::Wood)
            } else {
                buy(TradeResource::Stone)
            }
        } else if self.debt(turn, eco) && u32::from(prices.wood) * 4 / 3 + 5 < s.gold {
            buy(TradeResource::Wood)
        } else if s.wood < 60 && s.gold < 150 && hewn < 40 && s.stone >= 100 {
            // The plank trap: without the hundred for a camp nothing ever moves again.
            sell(TradeResource::Stone)
        } else if s.stone >= keep + 100 && prices.stone > 40 {
            sell(TradeResource::Stone)
        } else if s.wood > 900 && prices.wood > 30 {
            sell(TradeResource::Wood)
        } else if !saving
            && prices.food > 30
            && ((s.food > 1800 && s.gold < 1200) || (castle && s.food > 900 && s.gold < 250))
        {
            sell(TradeResource::Food)
        } else if settling && s.gold > if towns < 3 { 400 } else { 900 } && prices.stone < 300 {
            buy(TradeResource::Stone)
        } else if stones && s.stone < 660 && s.gold > 800 && prices.stone < 300 {
            // The stones of the next Castle.
            buy(TradeResource::Stone)
        } else if s.wood < 120
            && (s.gold > 900 || s.gold > 220 && hewn < 60)
            && u32::from(prices.wood) * 3 / 2 < s.gold
        {
            // Gold never runs out: a high price is better than Ranges that stand still.
            buy(TradeResource::Wood)
        } else if (s.gold > spare && hungry && u32::from(prices.food) * 2 < s.gold)
            || (s.gold > 2000 && s.food < 1200)
        {
            buy(TradeResource::Food)
        } else if s.gold > 600 && s.wood < 150 && prices.wood < 200 {
            buy(TradeResource::Wood)
        } else {
            None
        };
        let quiet = order.is_none();
        if let Some(order) = order {
            self.send(turn, order, Ask::Other);
        }
        // Mountains of food and wood beside no gold: any price is a good price.
        if castle && !saving && s.gold < 1500 {
            if s.food > 2600 {
                let order = Order::MarketSell {
                    building,
                    resource: TradeResource::Food,
                };
                self.send(turn, order, Ask::Other);
            }
            if s.wood > 1800 && quiet {
                let order = Order::MarketSell {
                    building,
                    resource: TradeResource::Wood,
                };
                self.send(turn, order, Ask::Other);
            }
        }
    }
}

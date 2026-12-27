//! The Market of a grown realm.
use super::super::{Ai, Ask, Turn};
use super::Dealing;
use aoe_sdk::{Age, Building, BuildingKind as B, Economy, Order, TradeResource};

impl Ai {
    pub(super) fn trade(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        dealing: Dealing,
    ) {
        let Dealing {
            saving,
            farmless,
            towns,
            forting,
        } = dealing;
        let Some(market) = buildings
            .iter()
            .find(|b| b.kind() == B::Market && b.complete())
        else {
            return;
        };
        if !self.due("market", turn.now, turn.hz) {
            return;
        }
        let mut s = eco.stockpile();
        // The purse of the Imperial Age is not for trading.
        s.gold = s.gold.saturating_sub(self.purse);
        let prices = eco.market_prices();
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        let building = market.id();
        let buy = |resource| Some(Order::MarketBuy { building, resource });
        let sell = |resource| Some(Order::MarketSell { building, resource });
        let cost = |price: u16| u32::from(price) * 4 / 3 + 5;
        let (wood, food, stone) = (cost(prices.wood), cost(prices.food), cost(prices.stone));
        let debt = self
            .start
            .owed
            .is_some_and(|(kind, _)| s.wood < turn.building_cost(kind).wood);
        // What the age costs is out of reach already.
        let reserve = 60;
        let plenty = if eco.age() == Age::Castle { 900 } else { 500 };
        let keep = if castle || forting {
            800
        } else if towns < 3 {
            200
        } else {
            100
        };
        let hungry = s.food
            < match (saving, castle) {
                (true, true) => 1100,
                (true, false) => 805,
                _ => 180,
            };
        let mineless = !buildings.iter().any(|b| b.kind() == B::MiningCamp);
        #[allow(clippy::if_same_then_else)] // each trade has its own reason, in order
        let order = if self.dry && s.wood < 400 && s.gold >= wood + 20 && !(saving && s.wood > 120)
        {
            buy(TradeResource::Wood)
        } else if self.dry && mineless && s.stone >= 100 {
            // The first stone pays the planks of the mine.
            sell(TradeResource::Stone)
        } else if debt && s.gold >= wood + reserve {
            buy(TradeResource::Wood)
        } else if debt && s.gold < 400 && s.food > if saving { 900 } else { 500 } {
            sell(TradeResource::Food)
        } else if s.stone >= keep + 100 && prices.stone > 40 {
            sell(TradeResource::Stone)
        } else if s.wood > 900 && prices.wood > 30 {
            sell(TradeResource::Wood)
        } else if s.wood < 150
            && s.gold >= wood + reserve + 60
            && (wood < 300 || s.gold > 900 || s.wood < 60)
        {
            buy(TradeResource::Wood)
        } else if hungry
            && s.gold >= food + if farmless { 60 } else { reserve + 100 }
            && (food < 350 || s.gold > 900 || s.food < 60)
            // Gold beyond the next fifty swords is worth more as their food.
            || (!saving && s.gold > plenty && s.food < 700 && food < 300)
        {
            buy(TradeResource::Food)
        } else if forting && s.stone < 650 && s.gold > 900 && stone < 380 {
            buy(TradeResource::Stone)
        } else if !saving
            && prices.food > 25
            && ((s.food > 2000 && s.gold < 500) || (s.food > 1000 && (s.gold < 80 || s.wood < 100)))
        {
            sell(TradeResource::Food)
        } else {
            None
        };
        if let Some(order) = order {
            self.send(turn, order, Ask::Other("trade"));
        }
        // Mountains of food and wood beside no gold: any price is a good price.
        if castle && s.gold < 600 {
            let lots = |have: u32, keep: u32| (have.saturating_sub(keep) / 400).min(4);
            let food_lots = if saving { 0 } else { lots(s.food, 2600) };
            for (resource, n) in [
                (TradeResource::Food, food_lots),
                (TradeResource::Wood, lots(s.wood, 1300)),
            ] {
                for _ in 0..n {
                    let order = Order::MarketSell { building, resource };
                    self.send(turn, order, Ask::Other("trade"));
                }
            }
        }
        // A people without fields eats from the Market.
        if farmless && castle && s.food < 600 {
            let fed = (s.gold.saturating_sub(120) / food.max(1)).min(4);
            for _ in 0..fed {
                let order = Order::MarketBuy {
                    building,
                    resource: TradeResource::Food,
                };
                self.send(turn, order, Ask::Other("trade"));
            }
            if s.gold < 700 {
                for _ in 0..(s.wood.saturating_sub(400) / 200).min(3) {
                    let order = Order::MarketSell {
                        building,
                        resource: TradeResource::Wood,
                    };
                    self.send(turn, order, Ask::Other("trade"));
                }
            }
        }
    }
}

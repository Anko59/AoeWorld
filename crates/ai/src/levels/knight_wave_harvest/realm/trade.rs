//! Buying what is short and selling what piles up at the Market.
use super::super::{Ai, Ask, Turn};
use aoe_sdk::{Age, Building, BuildingKind, Economy, Order, Tech, TradeResource};

impl Ai {
    pub(super) fn trade(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        saving: bool,
    ) {
        let Some(market) = buildings
            .iter()
            .find(|b| b.kind() == BuildingKind::Market && b.complete())
        else {
            return;
        };
        let pace = if eco.stockpile().food > 3000 {
            turn.hz / 2
        } else {
            3 * turn.hz
        };
        if !self.due("market", turn.now, pace) {
            return;
        }
        let towns = buildings
            .iter()
            .filter(|b| b.kind() == BuildingKind::TownCenter)
            .count();
        let s = eco.stockpile();
        let prices = eco.market_prices();
        let building = market.id();
        let farmless = turn
            .world
            .civilisation()
            .is_some_and(|c| !c.building_available(BuildingKind::Farm));
        let castle_ready = saving && s.food >= 750 && s.gold >= 190;
        let food_goal = if eco.age() == Age::Feudal && (farmless || saving) {
            800
        } else {
            350
        };
        let gold_floor = if eco.age() == Age::Feudal { 210 } else { 100 };
        let scarce_food = farmless || eco.state.recent_deliveries[0] < 130 || s.food < 110;
        let fee = if eco.has_researched(Tech::Guilds) {
            115
        } else {
            130
        };
        let price = |base| u32::from(base) * fee / 100;
        let rebuild = towns == 0 && eco.age() >= Age::Castle;
        if rebuild && s.stone < turn.building_cost(BuildingKind::TownCenter).stone {
            if s.gold >= price(prices.stone) {
                turn.bank.gold = turn.bank.gold.saturating_sub(price(prices.stone));
                let order = Order::MarketBuy {
                    building,
                    resource: TradeResource::Stone,
                };
                self.send(turn, order, Ask::Other);
            } else if s.wood >= 160 {
                turn.bank.wood = turn.bank.wood.saturating_sub(100);
                let order = Order::MarketSell {
                    building,
                    resource: TradeResource::Wood,
                };
                self.send(turn, order, Ask::Other);
            }
            return;
        }
        let buy = if s.wood < 130 && s.gold >= price(prices.wood) + gold_floor && !castle_ready {
            Some((TradeResource::Wood, price(prices.wood)))
        } else if s.food < food_goal
            && scarce_food
            && !castle_ready
            && s.gold >= price(prices.food) + gold_floor
        {
            Some((TradeResource::Food, price(prices.food)))
        } else if (s.stone < 100 && towns < 5 && s.gold > price(prices.stone) + 500
            || s.stone < 650 && towns >= 2 && s.gold > price(prices.stone) + 1100)
            && eco.age() >= Age::Castle
        {
            Some((TradeResource::Stone, price(prices.stone)))
        } else {
            None
        };
        let order = if let Some((resource, price)) = buy {
            turn.bank.gold = turn.bank.gold.saturating_sub(price);
            Some(Order::MarketBuy { building, resource })
        } else if s.wood
            > (if farmless || (s.gold < 120 && eco.state.recent_deliveries[2] < 60) {
                275
            } else {
                750
            })
            && s.gold < 900
            && prices.wood >= 20
        {
            turn.bank.wood = turn.bank.wood.saturating_sub(100);
            Some(Order::MarketSell {
                building,
                resource: TradeResource::Wood,
            })
        } else if s.stone >= 200
            && eco.age() == Age::Feudal
            && s.gold < 410
            && (farmless || s.wood < 160)
        {
            turn.bank.stone = turn.bank.stone.saturating_sub(100);
            Some(Order::MarketSell {
                building,
                resource: TradeResource::Stone,
            })
        } else if (s.food > 1500 || (s.food > 650 && eco.state.recent_deliveries[0] > 420))
            && s.gold < 350
            && prices.food > 30
            || s.food > 3000 && s.gold < 3000
        {
            turn.bank.food = turn.bank.food.saturating_sub(100);
            Some(Order::MarketSell {
                building,
                resource: TradeResource::Food,
            })
        } else {
            None
        };
        if let Some(order) = order {
            self.send(turn, order, Ask::Other);
        }
    }
}

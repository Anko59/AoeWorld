//! The AI market price guards: it refuses to sell below
//! `AI_MIN_SELL_PRICE` and to buy above `AI_MAX_BUY_PRICE`.
use aoe_sdk::{BuildingKind, Order};

use super::{eco, play_fresh};
use crate::tests::fake::{FakeWorld, base, building};
use crate::view::Economy;

fn world(economy: Economy) -> FakeWorld {
    let (units, mut buildings) = base(4);
    buildings.push(building(700, BuildingKind::Market, (54, 50)));
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(economy);
    world
}

fn market_orders(seat: &crate::tests::fake::Recorder) -> Vec<&Order> {
    seat.orders
        .iter()
        .filter(|o| {
            matches!(
                o,
                Order::MarketBuy { .. } | Order::MarketSell { .. } | Order::MarketTrade { .. }
            )
        })
        .collect()
}

#[test]
fn ai_refuses_to_sell_below_the_minimum_price() {
    for (price, sells) in [(49, false), (50, true)] {
        let mut economy = eco(5_000, 200, 100, 4, 10);
        economy.food_price = price;
        let (_, seat) = play_fresh(&world(economy));
        let orders = market_orders(&seat);
        assert_eq!(
            orders.iter().any(|o| matches!(o, Order::MarketSell { .. })),
            sells,
            "food price {price}"
        );
        if sells {
            assert_eq!(orders.len(), 1, "food price {price}");
        }
    }
}

#[test]
fn ai_refuses_to_buy_above_the_maximum_price() {
    for (price, buys) in [(300, true), (301, false)] {
        let mut economy = eco(2_000, 200, 5_000, 4, 10);
        economy.wood_price = price;
        let (_, seat) = play_fresh(&world(economy));
        let orders = market_orders(&seat);
        assert_eq!(
            orders.iter().any(|o| matches!(o, Order::MarketBuy { .. })),
            buys,
            "wood price {price}"
        );
        if buys {
            assert_eq!(orders.len(), 1, "wood price {price}");
        }
    }
}

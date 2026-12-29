//! The AI market price guards: it refuses to sell below
//! `AI_MIN_SELL_PRICE` and to buy above `AI_MAX_BUY_PRICE`.
use aoe_sdk::{Age, BuildingKind, Order, TradeResource};

use super::{eco, play_fresh, with_age};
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

/// A Castle Age economy with only surplus food to sell, at `food_price`.
fn food_surplus(food_price: u16) -> Economy {
    let mut economy = with_age(eco(9_000, 500, 0, 4, 10), Age::Castle, &[]);
    economy.food_price = food_price;
    economy.stone = 0;
    economy
}

#[test]
fn a_bulk_sale_stops_where_its_last_lot_would_fall_below_the_floor() {
    // Each lot lowers the price by MARKET_PRICE_STEP (3): from 56 the lots
    // sell at 56, 53 and 50, and a fourth would sell at 47.
    let (_, seat) = play_fresh(&world(food_surplus(56)));
    let orders = market_orders(&seat);
    assert_eq!(orders.len(), 1);
    assert!(
        matches!(
            orders[0],
            Order::MarketTrade {
                resource: TradeResource::Food,
                buy: false,
                lots: 3,
                ..
            }
        ),
        "expected three lots, got {orders:?}"
    );
}

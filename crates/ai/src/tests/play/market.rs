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

#[test]
fn ai_refuses_to_sell_below_the_minimum_price() {
    for (price, sells) in [(49, false), (50, true)] {
        let mut economy = eco(5_000, 500, 100, 4, 10);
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

#[test]
fn a_sale_at_exactly_the_floor_is_one_lot_and_below_it_sells_nothing() {
    let (_, seat) = play_fresh(&world(food_surplus(50)));
    let orders = market_orders(&seat);
    assert!(
        matches!(orders.as_slice(), [Order::MarketSell { .. }]),
        "a price at the floor sells one lot, got {orders:?}"
    );
    let (_, seat) = play_fresh(&world(food_surplus(49)));
    assert!(market_orders(&seat).is_empty());
}

/// #2290: a realm out of wood (50) beside a food glut sold nothing at the
/// floor price and bought nothing without 1,400 gold, so its idle villagers
/// never found work again. It now sells food at any price and buys wood first.
#[test]
fn a_realm_out_of_wood_sells_food_below_the_usual_floor() {
    let mut economy = with_age(eco(90_000, 50, 0, 4, 10), Age::Castle, &[]);
    economy.food_price = 30;
    let (_, seat) = play_fresh(&world(economy));
    let orders = market_orders(&seat);
    assert!(
        matches!(
            orders.as_slice(),
            [Order::MarketTrade {
                resource: TradeResource::Food,
                buy: false,
                ..
            }]
        ),
        "expected a food sale at price 30, got {orders:?}"
    );
}

#[test]
fn a_realm_out_of_wood_buys_it_with_gold_below_the_reserve() {
    let economy = with_age(eco(90_000, 50, 1_000, 4, 10), Age::Castle, &[]);
    let (_, seat) = play_fresh(&world(economy));
    let orders = market_orders(&seat);
    assert!(
        matches!(
            orders.as_slice(),
            [Order::MarketBuy {
                resource: TradeResource::Wood,
                ..
            }]
        ),
        "expected a wood purchase, got {orders:?}"
    );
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

#[test]
fn a_food_glut_at_a_dumped_price_does_not_stop_the_sale_of_wood() {
    let mut economy = with_age(eco(90_000, 20_000, 0, 4, 10), Age::Castle, &[]);
    economy.food_price = 49;
    economy.stone = 0;
    let (_, seat) = play_fresh(&world(economy));
    let orders = market_orders(&seat);
    assert!(
        matches!(
            orders.as_slice(),
            [Order::MarketTrade {
                resource: TradeResource::Wood,
                buy: false,
                ..
            }]
        ),
        "wood sells at 100 while food waits at 49, got {orders:?}"
    );
}

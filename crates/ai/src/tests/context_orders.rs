//! The order budget and `Context::order` (`ai/aoe_ai/context.py`).
use aoe_sdk::{EntityId, Order};

use super::fake::{FakeWorld, base, with_context};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::context::OrderBudgetExhausted;

fn world() -> FakeWorld {
    let (units, buildings) = base(3);
    FakeWorld::new(units, buildings)
}

fn gather(unit: u32, resource: u64) -> Order {
    Order::Gather {
        unit: EntityId(unit),
        resource,
    }
}

#[test]
fn orders_stop_at_the_per_decision_budget_and_send_nothing_more() {
    let world = world();
    let mut board = Blackboard::default();
    let config = Config {
        orders_per_decision: 3,
        ..Config::default()
    };
    let (results, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
        let results: Vec<Option<u64>> =
            (1..=5).map(|i| ctx.order("gather", gather(i, 7))).collect();
        assert_eq!(ctx.orders, 3);
        assert_eq!(ctx.require_order_budget(), Err(OrderBudgetExhausted));
        results
    });
    assert_eq!(results, vec![Some(1), Some(2), Some(3), None, None]);
    assert_eq!(seat.orders.len(), 3);
    assert_eq!(board.tracked.len(), 3);
    assert_eq!(board.stats.get("orders").copied(), Some(3));
}

#[test]
fn the_oldest_tracked_orders_are_dropped_when_too_many_await_a_verdict() {
    let world = world();
    let mut board = Blackboard::default();
    let config = Config {
        orders_per_decision: 10_000,
        ..Config::default()
    };
    with_context(&world, &[], &mut board, &config, |ctx| {
        for i in 0..4100 {
            ctx.order("stop", Order::Stop { unit: EntityId(i) });
        }
    });
    // The 4097th order tips the table over 4096: the 1024 lowest sequences go.
    assert_eq!(board.tracked.len(), 4100 - 1024);
    assert_eq!(board.tracked.keys().next().copied(), Some(1025));
    assert!(board.tracked.contains_key(&4100));
}

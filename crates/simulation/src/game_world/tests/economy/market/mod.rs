//! Market trading regressions pinned to the DE constants cited above.
use super::buildings::{set_stock, stock};
use super::*;
use crate::MarketPrices;
mod trade;
mod trade_allies;
mod trade_partners;

fn market(world: &mut GameWorld, x: i32) -> EntityId {
    let rect = TileRect::new(
        TileCoord::new(x, 80),
        TileCoord::new(x + BuildingKind::Market.rules().side, 84),
    );
    world
        .insert_building(PlayerId(0), BuildingKind::Market, rect, true)
        .unwrap()
}

fn prices(world: &GameWorld) -> MarketPrices {
    world.player_economy(PlayerId(0)).unwrap().market_prices
}

#[test]
fn unaffordable_trades_are_refused_without_touching_state() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    set_stock(&mut world, 5_000, 0, 129, 0);
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_market_buy(PlayerId(0), id, ResourceKind::Food),
        Err(EconomyError::InsufficientResources)
    );
    let (prices, s) = (prices(&world), world.player_economy(PlayerId(0)).unwrap());
    assert_eq!(
        (prices.food, s.stockpile.food, s.stockpile.gold),
        (100, 5_000, 129)
    );
    assert_eq!(world.canonical_hash(), before);
    assert_eq!(
        world.issue_market_sell(PlayerId(0), id, ResourceKind::Wood),
        Err(EconomyError::InsufficientResources)
    );
    assert_eq!(world.canonical_hash(), before);
    // Exactly 130 gold buys exactly one lot.
    set_stock(&mut world, 5_000, 0, 130, 0);
    world
        .issue_market_buy(PlayerId(0), id, ResourceKind::Food)
        .unwrap();
    let (food, _, gold, _) = stock(&world);
    assert_eq!((food, gold), (5_100, 0));
}

#[test]
fn a_bulk_order_stops_where_the_stockpile_ends_and_keeps_what_it_did() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    set_stock(&mut world, 0, 250, 0, 0);
    // Only two whole lots exist: the order sells those and reports two.
    assert_eq!(
        world.issue_market_trade(PlayerId(0), id, ResourceKind::Wood, false, 20_000),
        Ok(2)
    );
    assert_eq!(stock(&world).1, 50);
    assert_eq!(prices(&world).wood, 94);
    // No whole lot left: nothing changes and the order is refused.
    assert_eq!(
        world.issue_market_trade(PlayerId(0), id, ResourceKind::Wood, false, 5),
        Err(EconomyError::InsufficientResources)
    );
}

#[test]
fn a_successful_trade_restarts_only_its_commodity_recovery_after_restore() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    let player = PlayerId(0);
    set_stock(&mut world, 0, 100, 1_000, 0);
    world
        .issue_market_buy(player, id, ResourceKind::Food)
        .unwrap();
    world
        .issue_market_sell(player, id, ResourceKind::Wood)
        .unwrap();
    for _ in 0..10 {
        world.advance();
    }
    world
        .issue_market_buy(player, id, ResourceKind::Food)
        .unwrap();
    assert_eq!(
        world.issue_market_sell(player, id, ResourceKind::Wood),
        Err(EconomyError::InsufficientResources)
    );

    let bytes = postcard::to_allocvec(&world.snapshot([0; 32]).unwrap()).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let mut restored = super::super::world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();

    let recovery = 60 * u64::from(world.config().tick_hz);
    for _ in 10..recovery {
        world.advance();
        restored.advance();
        assert_eq!(prices(&world), prices(&restored));
    }
    assert_eq!(prices(&restored).wood, 98);
    assert_eq!(prices(&restored).food, 106);
    for _ in 0..10 {
        restored.advance();
    }
    assert_eq!(prices(&restored).food, 105);
}

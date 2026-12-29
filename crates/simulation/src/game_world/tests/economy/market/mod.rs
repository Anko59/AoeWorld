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

#[test]
fn reserve_follows_each_peak_even_when_the_king_spends_in_the_same_tick() {
    let (mut w, _, _) = village();
    let id = market(&mut w, 100);
    let p = PlayerId(0);
    set_stock(&mut w, 200, 1_001, 100, u32::MAX);
    let initial = w.player_economy(p).unwrap();
    assert_eq!(initial.reserve_share(), Some(10));
    assert_eq!(initial.manager_reserve(), [20, 101, 10, 429_496_730]);
    assert_eq!(
        w.with_manager_funds(|w| w.issue_market_trade(p, id, ResourceKind::Wood, false, 10)),
        Ok(9)
    );
    let state = w.player_economy(p).unwrap();
    assert_eq!(state.stockpile.wood, 101);
    assert_eq!(state.reserve_wait(w.tick().0), [false, true, false, false]);
    w.issue_market_sell(p, id, ResourceKind::Wood).unwrap();
    let peak = w.player_economy(p).unwrap().stockpile.gold;
    w.issue_market_buy(p, id, ResourceKind::Food).unwrap();
    let state = w.player_economy(p).unwrap();
    assert_eq!(state.reserve_peaks(), [300, 1_001, peak, u32::MAX]);
    assert_eq!(state.manager_funds()[1], 0);
    assert_eq!(state.reserve_wait(w.tick().0), [false; 4]);
    let before = w.canonical_hash();
    assert_eq!(
        w.issue_manager_reserve(p, Some(101)),
        Err(EconomyError::InvalidReserve)
    );
    assert_eq!(w.canonical_hash(), before);
    w.issue_manager_reserve(p, Some(0)).unwrap();
    assert_ne!(w.canonical_hash(), before);
    assert_eq!(
        w.player_economy(p).unwrap().manager_funds(),
        state.stockpile.amounts()
    );
}

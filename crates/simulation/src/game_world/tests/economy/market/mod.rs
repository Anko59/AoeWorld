//! Market trading regressions pinned to the DE constants cited above.
use super::buildings::{set_stock, stock};
use super::*;
use crate::{MARKET_RULES, MarketPrices};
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
fn buying_charges_the_commission_then_raises_the_price() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    set_stock(&mut world, 0, 0, 263, 0);
    world
        .issue_market_buy(PlayerId(0), id, ResourceKind::Food)
        .unwrap();
    let (food, wood, gold, stone) = stock(&world);
    assert_eq!((food, wood, gold, stone), (100, 0, 133, 0));
    assert_eq!(prices(&world).food, 103);
    // The next lot costs the new price plus commission: 103 * 1.3 = 133 (floor).
    world
        .issue_market_buy(PlayerId(0), id, ResourceKind::Food)
        .unwrap();
    let (food, _, gold, _) = stock(&world);
    assert_eq!((food, gold), (200, 0));
    assert_eq!(prices(&world).food, 106);
}

#[test]
fn trades_require_an_owned_completed_market() {
    let (mut world, _, _) = village();
    assert_eq!(
        world.issue_market_buy(PlayerId(0), EntityId(9999), ResourceKind::Food),
        Err(EconomyError::UnknownEntity)
    );
    let rect = TileRect::new(TileCoord::new(100, 80), TileCoord::new(104, 84));
    let foreign = world
        .insert_building(PlayerId(1), BuildingKind::Market, rect, true)
        .unwrap();
    assert_eq!(
        world.issue_market_sell(PlayerId(0), foreign, ResourceKind::Food),
        Err(EconomyError::NotOwner)
    );
    let rect = TileRect::new(TileCoord::new(110, 80), TileCoord::new(114, 84));
    let foundation = world
        .insert_building(PlayerId(0), BuildingKind::Market, rect, false)
        .unwrap();
    assert_eq!(
        world.issue_market_buy(PlayerId(0), foundation, ResourceKind::Food),
        Err(EconomyError::UnderConstruction)
    );
    assert_eq!(
        world.issue_market_sell(PlayerId(0), foundation, ResourceKind::Food),
        Err(EconomyError::UnderConstruction)
    );
    let rect = TileRect::new(TileCoord::new(120, 80), TileCoord::new(122, 82));
    let house = world
        .insert_building(PlayerId(0), BuildingKind::House, rect, true)
        .unwrap();
    assert_eq!(
        world.issue_market_buy(PlayerId(0), house, ResourceKind::Food),
        Err(EconomyError::NoMarket)
    );
    let id = market(&mut world, 100);
    assert_eq!(
        world.issue_market_buy(PlayerId(0), id, ResourceKind::Gold),
        Err(EconomyError::InvalidResource)
    );
    assert_eq!(
        world.issue_market_sell(PlayerId(0), id, ResourceKind::Gold),
        Err(EconomyError::InvalidResource)
    );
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
fn trading_is_deterministic_and_prices_reach_the_replay_hash() {
    fn traded() -> GameWorld {
        let (mut world, _, _) = village();
        let id = market(&mut world, 100);
        set_stock(&mut world, 4_000, 3_000, 900, 2_000);
        world
            .issue_market_buy(PlayerId(0), id, ResourceKind::Food)
            .unwrap();
        world
            .issue_market_sell(PlayerId(0), id, ResourceKind::Wood)
            .unwrap();
        world.advance();
        world
    }
    let a = traded();
    let b = traded();
    assert_eq!(a.canonical_hash(), b.canonical_hash());
    assert_eq!(prices(&a).food, 103);
    assert_eq!(prices(&a).wood, 97);
    // The player block of the hash covers the prices: resetting one by hand
    // changes it.
    let mut c = traded();
    if let Some(player) = c.economy.players.get_mut(&PlayerId(0)) {
        player.market_prices.food = 100;
    }
    assert_ne!(c.canonical_hash(), a.canonical_hash());
}

#[test]
fn a_bulk_sale_is_exactly_the_same_lots_one_after_another() {
    let (mut single, _, _) = village();
    let (mut bulk, _, _) = village();
    let a = market(&mut single, 100);
    let b = market(&mut bulk, 100);
    set_stock(&mut single, 90_000, 0, 0, 0);
    set_stock(&mut bulk, 90_000, 0, 0, 0);
    for _ in 0..900 {
        single
            .issue_market_sell(PlayerId(0), a, ResourceKind::Food)
            .unwrap();
    }
    assert_eq!(
        bulk.issue_market_trade(PlayerId(0), b, ResourceKind::Food, false, 900),
        Ok(900)
    );
    assert_eq!(stock(&single), stock(&bulk));
    assert_eq!(prices(&single), prices(&bulk));
    // 900 lots walk the price to its 20-gold floor, so most lots pay 14.
    assert_eq!(prices(&bulk).food, MARKET_RULES.min_price);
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
fn ten_sales_recover_one_point_per_game_minute() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    let hz = u64::from(world.config().tick_hz);
    set_stock(&mut world, 10_000, 0, 0, 0);
    for _ in 0..10 {
        world
            .issue_market_sell(PlayerId(0), id, ResourceKind::Food)
            .unwrap();
    }
    // Ten sales at three points each: 100 - 30.
    assert_eq!(prices(&world).food, 70);
    for _ in 0..59 * hz {
        world.advance();
    }
    assert_eq!(prices(&world).food, 70, "still 30 points down after 59 s");
    for _ in 0..hz {
        world.advance();
    }
    assert_eq!(prices(&world).food, 71, "29 points down after one minute");
    for _ in 0..60 * hz {
        world.advance();
    }
    assert_eq!(prices(&world).food, 72, "28 points down after two minutes");
}

#[test]
fn a_bulk_sale_that_hits_the_floor_recovers_toward_the_base_price() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    let recovery = 60 * u64::from(world.config().tick_hz);
    // Execute one tick before the old global recovery boundary. The next
    // published state must still show the floor reached by the sale.
    for _ in 1..recovery {
        world.advance();
    }
    // Fund all lots after the wait so scout upkeep cannot consume sale stock.
    set_stock(&mut world, 100_000, 0, 0, 0);
    let lots = world
        .issue_market_trade(PlayerId(0), id, ResourceKind::Food, false, 1000)
        .unwrap();
    assert_eq!(lots, 1000);
    assert_eq!(prices(&world).food, aoe_core::MARKET_MIN_PRICE);
    // Gold sits far below 1000 lots at the starting price: the floor pays 14 per lot.
    assert!(stock(&world).2 < 1000 * 14 + 2000);
    for _ in 1..recovery {
        world.advance();
        assert_eq!(prices(&world).food, aoe_core::MARKET_MIN_PRICE);
    }
    world.advance();
    assert_eq!(prices(&world).food, aoe_core::MARKET_MIN_PRICE + 1);
    for _ in 0..(recovery * 9) {
        world.advance();
    }
    assert_eq!(prices(&world).food, aoe_core::MARKET_MIN_PRICE + 10);
    assert_eq!(
        prices(&world).wood,
        100,
        "a price already at base does not move"
    );
    // Seventy points below base (price 30) at one point per minute: seventy more minutes.
    for _ in 0..(recovery * 70) {
        world.advance();
    }
    assert_eq!(prices(&world).food, MARKET_RULES.base_price);
}

#[test]
fn market_lots_traded_counts_buys_and_sells_for_every_player() {
    let (mut world, _, _) = village();
    let id = market(&mut world, 100);
    assert_eq!(world.market_lots_traded(), 0);
    set_stock(&mut world, 1_000, 500, 1_000, 0);
    world
        .issue_market_buy(PlayerId(0), id, ResourceKind::Wood)
        .unwrap();
    world
        .issue_market_sell(PlayerId(0), id, ResourceKind::Food)
        .unwrap();
    assert_eq!(world.market_lots_traded(), 2);
    // A bulk order counts each lot it executed, and a refused order counts none.
    assert_eq!(
        world.issue_market_trade(PlayerId(0), id, ResourceKind::Food, false, 5),
        Ok(5)
    );
    assert_eq!(world.market_lots_traded(), 7);
    assert_eq!(
        world.issue_market_trade(PlayerId(0), id, ResourceKind::Stone, false, 5),
        Err(EconomyError::InsufficientResources)
    );
    assert_eq!(world.market_lots_traded(), 7);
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

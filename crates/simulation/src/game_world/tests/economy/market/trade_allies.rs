//! Trade between allies: a cart runs from an own market to an allied one and
//! its owner alone is paid.
use super::super::buildings::{set_stock, stock};
use super::super::*;
use super::trade::{feudal_world_with_market, feudal_world_with_markets, gold, train_cart};
use crate::DiplomaticStance;

const ALLY: PlayerId = PlayerId(1);

/// A world with an own market `a` and an allied one `b`, `far` tiles apart.
fn allied_world(far: i32, allied: bool) -> (GameWorld, EntityId, EntityId) {
    let (mut world, a) = feudal_world_with_market();
    let rect = TileRect::from_xywh(90 + far, 120, 4, 4);
    let b = world
        .insert_building(ALLY, BuildingKind::Market, rect, true)
        .unwrap();
    if allied {
        world
            .set_diplomatic_stance(PlayerId(0), ALLY, DiplomaticStance::Ally)
            .unwrap();
    }
    (world, a, b)
}

fn ally_gold(world: &GameWorld) -> u32 {
    world.player_economy(ALLY).unwrap().stockpile.gold
}

fn first_payment(world: &mut GameWorld) -> (u32, u64) {
    set_stock(world, 0, 0, 0, 0);
    for tick in 0..9000 {
        world.advance();
        if stock(world).2 > 0 {
            return (stock(world).2, tick);
        }
    }
    panic!("the cart was never paid");
}

#[test]
fn an_allied_round_trip_pays_the_cart_owner_only() {
    let (mut world, a, b) = allied_world(60, true);
    let cart = train_cart(&mut world, a);
    let tile = TileCoord::new(152, 122);
    let before = ally_gold(&world);
    world.issue_trade_at(PlayerId(0), cart, tile).unwrap();
    assert_eq!(world.economy.trade[&cart].to, Some(b));
    let (paid, _) = first_payment(&mut world);
    // Centres: market a at (90,80) and the ally's at (150,120).
    let expected = crate::game_world::economy::leg_gold(crate::UnitKind::TradeCart, 120, 80, 256);
    assert_eq!(paid, expected);
    assert!(paid > gold(crate::UnitKind::TradeCart, 40, 0, 256));
    assert_eq!(ally_gold(&world), before, "the ally earns nothing");
    // The cart carries the next leg's pay and loops back by itself.
    assert!(world.unit(cart).unwrap().carried.is_some());
    set_stock(&mut world, 0, 0, 0, 0);
    for _ in 0..9000 {
        world.advance();
        if stock(&world).2 > 0 {
            break;
        }
    }
    assert_eq!(stock(&world).2, expected, "paid again on the way back");
}

#[test]
fn only_allied_markets_are_accepted() {
    let (mut world, a, b) = allied_world(60, false);
    let cart = train_cart(&mut world, a);
    assert!(
        world.issue_trade(PlayerId(0), cart, b).is_err(),
        "an enemy market is no destination"
    );
    assert!(
        world
            .issue_trade_at(PlayerId(0), cart, TileCoord::new(152, 122))
            .is_err()
    );
    world
        .set_diplomatic_stance(PlayerId(0), ALLY, DiplomaticStance::Ally)
        .unwrap();
    world.issue_trade(PlayerId(0), cart, b).unwrap();
    // Breaking the alliance sends the cart home, to wait for another friend.
    world
        .set_diplomatic_stance(PlayerId(0), ALLY, DiplomaticStance::Enemy)
        .unwrap();
    for _ in 0..200 {
        world.advance();
    }
    let run = world.economy.trade[&cart];
    assert_eq!((run.from, run.to), (a, None));
}

#[test]
fn a_farther_ally_pays_more_than_a_nearer_one() {
    let pay = |far| {
        let (mut world, a, b) = allied_world(far, true);
        let cart = train_cart(&mut world, a);
        world.issue_trade(PlayerId(0), cart, b).unwrap();
        first_payment(&mut world).0
    };
    let (near, far) = (pay(30), pay(90));
    assert!(far > 2 * near, "{far} should be more than twice {near}");
}

#[test]
fn allied_trade_is_deterministic_and_wakes_rarely() {
    let run = || {
        let (mut world, a, b) = allied_world(60, true);
        let cart = train_cart(&mut world, a);
        world.issue_trade(PlayerId(0), cart, b).unwrap();
        let start = world
            .agenda
            .visited(crate::game_world::agenda::Phase::Trade);
        for _ in 0..1500 {
            world.advance();
        }
        let visits = world
            .agenda
            .visited(crate::game_world::agenda::Phase::Trade)
            - start;
        (world.canonical_hash(), visits)
    };
    let (first, visits) = run();
    assert_eq!(first, run().0);
    assert!(
        visits < 1500 / 8,
        "a walking cart is looked at {visits} times"
    );
}

#[test]
fn a_move_order_keeps_a_villagers_load() {
    let (mut world, _, _) = feudal_world_with_markets(40);
    let unit = world
        .spawn_villager(PlayerId(0), WorldPosition::new(100 * 256, 100 * 256))
        .unwrap();
    let index = world.lookup[&unit];
    let load = crate::CarriedResource {
        kind: aoe_map::ResourceKind::Wood,
        amount: 10,
    };
    world.units[index].state.carried = Some(load);
    world
        .issue_move(unit, WorldPosition::new(104 * 256, 100 * 256))
        .unwrap();
    assert_eq!(world.unit(unit).unwrap().carried, Some(load));
}

#[test]
fn a_loaded_cart_goes_on_trading_with_the_ally() {
    let (mut world, _, _) = village();
    world.complete_research(PlayerId(0), crate::Tech::FeudalAge, &mut Vec::new());
    let mut market = |player, x, y| {
        let rect = TileRect::from_xywh(x, y, 4, 4);
        world
            .insert_building(player, BuildingKind::Market, rect, true)
            .unwrap()
    };
    let own = market(PlayerId(0), 90, 80);
    let allied = market(ALLY, 130, 80);
    world
        .set_diplomatic_stance(PlayerId(0), ALLY, DiplomaticStance::Ally)
        .unwrap();
    let cart = train_cart(&mut world, own);
    world.issue_trade(PlayerId(0), cart, allied).unwrap();
    advance(&mut world, 100);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert!(
        first_payment(&mut restored).0 > 0,
        "the allied route still pays"
    );
}

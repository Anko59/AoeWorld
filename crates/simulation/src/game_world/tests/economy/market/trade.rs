//! Trade Cart runs from an own market to a friend's: training, distance-based pay, order cancellation.
use super::super::buildings::{set_stock, stock};
use super::super::*;
use crate::{DiplomaticStance, Tech};

pub(super) const FRIEND: PlayerId = PlayerId(1);

/// Gold of a leg whose centres are `tiles` apart on x and `dy` on y.
pub(super) fn gold(kind: UnitKind, tiles: u32, dy: u32, edge: i32) -> u32 {
    crate::game_world::economy::leg_gold(kind, tiles * 2, dy * 2, edge)
}

pub(super) fn market(world: &mut GameWorld, owner: PlayerId, x: i32, y: i32) -> EntityId {
    let rect = TileRect::from_xywh(x, y, 4, 4);
    world
        .insert_building(owner, BuildingKind::Market, rect, true)
        .unwrap()
}

pub(super) fn feudal_world_with_market() -> (GameWorld, EntityId) {
    let (mut world, _, _) = village();
    world.complete_research(PlayerId(0), Tech::FeudalAge, &mut Vec::new());
    let a = market(&mut world, PlayerId(0), 90, 80);
    (world, a)
}

/// An own market and a friend's, `far` tiles apart.
pub(super) fn feudal_world_with_markets(far: i32) -> (GameWorld, EntityId, EntityId) {
    let (mut world, a) = feudal_world_with_market();
    let b = market(&mut world, FRIEND, 90 + far, 80);
    world
        .set_diplomatic_stance(PlayerId(0), FRIEND, DiplomaticStance::Ally)
        .unwrap();
    (world, a, b)
}

pub(super) fn train_cart(world: &mut GameWorld, market: EntityId) -> EntityId {
    set_stock(world, 0, 100, 50, 0);
    let before = world.unit_count();
    world
        .issue_train(PlayerId(0), market, UnitKind::TradeCart)
        .unwrap();
    for _ in 0..2000 {
        world.advance();
        if world.unit_count() > before {
            break;
        }
    }
    world
        .units()
        .find(|u| u.kind == UnitKind::TradeCart)
        .expect("cart trained")
        .id
}

#[test]
fn trade_cart_shuttles_and_is_paid_on_arrival_at_each_end() {
    let (mut world, a, b) = feudal_world_with_markets(60);
    let cart = train_cart(&mut world, a);
    set_stock(&mut world, 0, 0, 0, 0);
    let expected = gold(UnitKind::TradeCart, 60, 0, 256);
    assert!(
        expected > 3,
        "a 60 tile route pays real gold, got {expected}"
    );
    let mut paid = Vec::new();
    let mut last = 0;
    for _ in 0..6000 {
        world.advance();
        let gold = stock(&world).2;
        if gold != last {
            paid.push(gold - last);
            last = gold;
        }
        if paid.len() == 2 {
            break;
        }
    }
    assert_eq!(paid, vec![expected, expected], "paid at b, then back at a");
    assert_eq!(world.counters()["sea_trade_gold"], 0);
    let unit = world.unit(cart).unwrap();
    let (fa, fb) = (
        world.building(a).unwrap().footprint,
        world.building(b).unwrap().footprint,
    );
    let near = |f: aoe_core::TileRect| {
        let t = unit.position.tile_floor();
        t.x >= f.min.x - 2 && t.x <= f.max.x + 1 && t.y >= f.min.y - 2 && t.y <= f.max.y + 1
    };
    assert!(near(fa) || near(fb));
}

#[test]
fn longer_routes_pay_more_and_a_manual_move_ends_the_run() {
    assert!(gold(UnitKind::TradeCart, 100, 0, 256) > 2 * gold(UnitKind::TradeCart, 50, 0, 256));
    assert!(gold(UnitKind::TradeCog, 60, 0, 256) > gold(UnitKind::TradeCart, 60, 0, 256));
    assert_eq!(gold(UnitKind::TradeCart, 5, 0, 256), 0);

    let (mut world, a, _) = feudal_world_with_markets(60);
    let cart = train_cart(&mut world, a);
    advance(&mut world, 20);
    assert!(world.economy.trade.contains_key(&cart));
    let to = WorldPosition::from_tile_center(TileCoord::new(80, 100)).unwrap();
    world.issue_move(cart, to).unwrap();
    assert!(!world.economy.trade.contains_key(&cart));
    // Ordering the cart to trade starts the loop again.
    world.issue_trade(PlayerId(0), cart, a).unwrap();
    assert!(world.economy.trade.contains_key(&cart));
}

#[test]
fn ordering_a_cart_parked_at_the_far_market_pays_only_after_it_walked_the_leg() {
    let (mut world, a, b) = feudal_world_with_markets(60);
    set_stock(&mut world, 0, 0, 0, 0);
    // Parked beside B, ordered to trade at A, repeatedly.
    let at = WorldPosition::from_tile_center(TileCoord::new(149, 82)).unwrap();
    let cart = world
        .spawn_kind(PlayerId(0), UnitKind::TradeCart, at)
        .unwrap();
    let footprint = world.building(a).unwrap().footprint;
    let mut seen_at_a = false;
    let mut paid = false;
    for tick in 0..8000 {
        if tick < 6 {
            world.issue_trade(PlayerId(0), cart, a).unwrap();
            assert_eq!(stock(&world).2, 0, "re-issuing the order earns nothing");
        }
        world.advance();
        let tile = world.unit(cart).unwrap().position.tile_floor();
        seen_at_a |= crate::game_world::economy::placement::adjacent(footprint, tile);
        if stock(&world).2 > 0 {
            assert!(seen_at_a, "paid before it ever reached A");
            paid = true;
            break;
        }
    }
    assert!(paid, "the A to B leg pays once walked");
    let _ = b;
}

#[test]
fn carts_trade_again_when_lost_markets_are_rebuilt() {
    let (mut world, a, b) = feudal_world_with_markets(40);
    train_cart(&mut world, a);
    world.destroy_building(a);
    world.destroy_building(b);
    // Long enough for the cart to end its walk and find no Market.
    advance(&mut world, 2000);
    let saved = world.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(world.config()).unwrap();
    loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    for mut world in [world, loaded] {
        set_stock(&mut world, 0, 0, 0, 0);
        market(&mut world, PlayerId(0), 90, 80);
        market(&mut world, FRIEND, 130, 80);
        assert!(earns(&mut world, 9000), "the cart never traded again");
    }
}

/// Whether a cart brings gold home within `ticks`.
pub(super) fn earns(world: &mut GameWorld, ticks: u32) -> bool {
    (0..ticks).any(|_| {
        world.advance();
        stock(world).2 > 0
    })
}

/// A Market nobody can walk to: walls stand all round it.
fn sealed_market(world: &mut GameWorld, owner: PlayerId, x: i32) -> EntityId {
    let id = market(world, owner, x, 80);
    seal_market(world, owner, x);
    id
}

fn seal_market(world: &mut GameWorld, owner: PlayerId, x: i32) {
    let rect = TileRect::from_xywh(x, 80, 4, 4);
    for tile in crate::game_world::economy::placement::perimeter(rect) {
        let wall = TileRect::from_xywh(tile.x, tile.y, 1, 1);
        world
            .insert_building(owner, BuildingKind::StoneWall, wall, true)
            .unwrap();
    }
}

#[test]
fn a_cart_refused_the_return_leg_waits_empty_and_idle() {
    let (mut world, a, _) = feudal_world_with_markets(60);
    let cart = train_cart(&mut world, a);
    while world.unit(cart).unwrap().position.tile_floor().x < 110 {
        world.advance();
    }
    seal_market(&mut world, PlayerId(0), 90);
    set_stock(&mut world, 0, 0, 0, 0);
    assert!(earns(&mut world, 4_000));
    let unit = world.unit(cart).unwrap();
    assert_eq!((unit.carried, unit.task), (None, crate::UnitTask::Idle));
}

#[test]
fn a_cart_sent_to_a_sealed_market_starts_from_another() {
    let (mut world, a, _) = feudal_world_with_markets(40);
    let sealed = sealed_market(&mut world, PlayerId(0), 170);
    let cart = train_cart(&mut world, a);
    set_stock(&mut world, 0, 0, 0, 0);
    world.issue_trade(PlayerId(0), cart, sealed).unwrap();
    assert!(earns(&mut world, 9000), "the cart stands and waits");
}

#[test]
fn a_cart_finds_the_reachable_market_behind_two_sealed_ones() {
    let (mut world, a, _) = feudal_world_with_markets(20);
    for x in [150, 170] {
        sealed_market(&mut world, FRIEND, x);
    }
    train_cart(&mut world, a);
    set_stock(&mut world, 0, 0, 0, 0);
    assert!(
        earns(&mut world, 6000),
        "the cart never reached the near market"
    );
}

pub(super) fn load(saved: &GameWorld) -> GameWorld {
    let snapshot = saved.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    loaded
}

#[test]
fn a_loaded_cart_keeps_its_route_and_a_stopped_one_stands_still() {
    let (mut saved, a, _) = feudal_world_with_markets(60);
    let chosen = market(&mut saved, PlayerId(0), 90, 120);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let cart = |world: &mut GameWorld, y| {
        world
            .spawn_kind(PlayerId(0), UnitKind::TradeCart, at(96, y))
            .unwrap()
    };
    let (trading, stopped) = (cart(&mut saved, 82), cart(&mut saved, 86));
    saved.issue_trade(PlayerId(0), trading, chosen).unwrap();
    saved.issue_trade(PlayerId(0), stopped, a).unwrap();
    advance(&mut saved, 40);
    saved.issue_stop(PlayerId(0), stopped).unwrap();
    let run = saved.economy.trade[&trading];
    assert_eq!(run.from, chosen);

    let mut loaded = load(&saved);
    assert_eq!(loaded.economy.trade.get(&trading), Some(&run));
    assert!(!loaded.economy.trade.contains_key(&stopped));
    let stands = loaded.unit(stopped).unwrap().position;
    let gold = stock(&loaded).2;
    advance(&mut loaded, 6_000);
    assert!(stock(&loaded).2 > gold, "the route is walked and paid");
    assert_eq!(loaded.unit(stopped).unwrap().position, stands);
}

#[test]
fn a_loaded_cart_between_two_markets_keeps_its_load_and_is_paid() {
    let (mut saved, a, b) = feudal_world_with_markets(60);
    let cart = train_cart(&mut saved, a);
    while saved.unit(cart).unwrap().position.tile_floor().x < 110 {
        saved.advance();
    }
    set_stock(&mut saved, 0, 0, 0, 0);
    let load_carried = saved.unit(cart).unwrap().carried;
    assert!(load_carried.is_some());
    let mut loaded = load(&saved);
    assert_eq!(loaded.economy.trade[&cart].to, Some(b));
    assert_eq!(loaded.unit(cart).unwrap().carried, load_carried);
    let leg = gold(UnitKind::TradeCart, 60, 0, 256);
    for _ in 0..2_000 {
        loaded.advance();
        if stock(&loaded).2 > 0 {
            break;
        }
    }
    assert_eq!(stock(&loaded).2, leg);
}

/// So an older save is converted, which names no route.
#[test]
fn a_loaded_cart_whose_run_starts_at_itself_finds_a_market() {
    let (mut saved, a, _) = feudal_world_with_markets(40);
    let cart = train_cart(&mut saved, a);
    let mut snapshot = saved.snapshot([0; 32]).unwrap();
    snapshot.trades[0].from = cart;
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    set_stock(&mut loaded, 0, 0, 0, 0);
    assert!(earns(&mut loaded, 9000), "the cart never traded again");
}

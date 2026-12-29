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

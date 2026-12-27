//! Who may be traded with: friends only, the farthest first, and never oneself.
use super::super::buildings::{set_stock, stock};
use super::super::*;
use super::trade::{
    FRIEND, earns, feudal_world_with_market, feudal_world_with_markets, load, market, train_cart,
};
use crate::DiplomaticStance;
use aoe_core::AlertKind;

const OWN: PlayerId = PlayerId(0);

fn waits_told(world: &GameWorld) -> usize {
    world.hierarchy_alerts(OWN).map_or(0, |log| {
        log.iter()
            .filter(|alert| alert.kind == AlertKind::TraderWaits)
            .count()
    })
}

fn befriend(world: &mut GameWorld, stance: DiplomaticStance) {
    world.set_diplomatic_stance(OWN, FRIEND, stance).unwrap();
}

#[test]
fn two_own_markets_are_no_route_and_the_owner_is_told_once() {
    let (mut world, a) = feudal_world_with_market();
    let b = market(&mut world, OWN, 150, 80);
    let cart = train_cart(&mut world, a);
    set_stock(&mut world, 0, 0, 0, 0);
    assert!(!earns(&mut world, 4_000), "paid between two own markets");
    assert_eq!(world.economy.trade[&cart].to, None);
    assert_eq!(world.unit(cart).unwrap().carried, None);
    // Sent to the other one by hand it walks there and waits again.
    world.issue_trade(OWN, cart, b).unwrap();
    assert!(!earns(&mut world, 4_000), "paid between two own markets");
    let second = train_cart_beside(&mut world);
    world.issue_trade(OWN, second, b).unwrap();
    advance(&mut world, 200);
    assert_eq!(
        waits_told(&world),
        2,
        "once for each order, not for each cart"
    );
    let log = world.hierarchy_alerts(OWN).unwrap();
    assert!(log.last().unwrap().text.contains("a friend's Market"));
    // The first friend with a market sets both going.
    market(&mut world, FRIEND, 200, 80);
    befriend(&mut world, DiplomaticStance::Ally);
    assert!(
        earns(&mut world, 6_000),
        "a friend's market starts the trade"
    );
}

fn train_cart_beside(world: &mut GameWorld) -> EntityId {
    let at = WorldPosition::from_tile_center(TileCoord::new(149, 82)).unwrap();
    world.spawn_kind(OWN, UnitKind::TradeCart, at).unwrap()
}

#[test]
fn the_farthest_friend_is_the_partner() {
    let (mut world, a, _) = feudal_world_with_markets(40);
    let far = market(&mut world, FRIEND, 180, 80);
    let _farther_own = market(&mut world, OWN, 210, 80);
    let cart = train_cart(&mut world, a);
    advance(&mut world, 100);
    assert_eq!(world.economy.trade[&cart].to, Some(far));
}

/// So an old save has them: a cart on its way between two markets of its owner.
#[test]
fn a_loaded_run_between_two_own_markets_ends_without_pay() {
    let (mut saved, a, b) = feudal_world_with_markets(60);
    let other = market(&mut saved, OWN, 150, 110);
    let cart = train_cart(&mut saved, a);
    while saved.unit(cart).unwrap().position.tile_floor().x < 110 {
        saved.advance();
    }
    assert!(saved.unit(cart).unwrap().carried.is_some());
    let mut snapshot = saved.snapshot([0; 32]).unwrap();
    assert_eq!(snapshot.trades[0].to, Some(b));
    snapshot.trades[0].to = Some(other);
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    befriend(&mut loaded, DiplomaticStance::Neutral);
    set_stock(&mut loaded, 0, 0, 0, 0);
    assert!(!earns(&mut loaded, 4_000), "paid at an own market");
    assert_eq!(loaded.economy.trade[&cart].to, None);
    assert_eq!(loaded.unit(cart).unwrap().carried, None);
}

#[test]
fn a_friend_lost_on_the_way_ends_the_leg_and_a_save_keeps_the_wait() {
    let (mut world, a, _) = feudal_world_with_markets(60);
    let cart = train_cart(&mut world, a);
    while world.unit(cart).unwrap().position.tile_floor().x < 110 {
        world.advance();
    }
    befriend(&mut world, DiplomaticStance::Enemy);
    set_stock(&mut world, 0, 0, 0, 0);
    assert!(!earns(&mut world, 4_000), "paid at an enemy's market");
    let waits = world.unit(cart).unwrap();
    assert_eq!((waits.carried, waits.task), (None, crate::UnitTask::Idle));
    let mut loaded = load(&world);
    set_stock(&mut loaded, 0, 0, 0, 0);
    befriend(&mut loaded, DiplomaticStance::Ally);
    assert!(
        earns(&mut loaded, 4_000),
        "the old friend is a partner again"
    );
    assert!(stock(&loaded).2 > 0);
}

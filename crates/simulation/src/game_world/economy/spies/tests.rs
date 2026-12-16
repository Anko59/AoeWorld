//! The Spy (#2133): hidden from enemy auto-targeting until it attacks, stands in a Town
//! Center's sight or is seen by a scout; ten seconds later it hides again; saves keep it.
use crate::{Age, BuildingKind, GameWorld, Stockpile, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn world() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(2133)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w
}

fn advance(w: &mut GameWorld, seconds: u64) {
    for _ in 0..seconds * u64::from(w.config().tick_hz) {
        w.advance();
    }
}

fn hp(w: &GameWorld, id: EntityId) -> u16 {
    w.unit(id).map_or(0, |u| u.hp)
}

fn spy_and_militia(w: &mut GameWorld) -> (EntityId, EntityId) {
    let spy = w.spawn_kind(P0, UnitKind::Spy, at(60, 60)).unwrap();
    let militia = w.spawn_kind(P1, UnitKind::Militia, at(61, 60)).unwrap();
    (spy, militia)
}

#[test]
fn enemy_militia_ignores_a_disguised_spy_next_to_it() {
    let mut w = world();
    let (spy, militia) = spy_and_militia(&mut w);
    let full = hp(&w, spy);
    advance(&mut w, 8);
    assert_eq!(hp(&w, spy), full);
    assert_eq!(w.unit(militia).unwrap().attack_target, None);
    assert!(!w.spy_revealed(spy));
    assert_eq!(w.spies_revealed(), 0);
}

#[test]
fn an_attack_order_on_a_hidden_spy_is_refused_until_it_is_revealed() {
    let mut w = world();
    let (spy, militia) = spy_and_militia(&mut w);
    assert!(w.issue_attack(P1, militia, spy).is_err());
    w.reveal_spy(spy);
    assert!(w.issue_attack(P1, militia, spy).is_ok());
}

#[test]
fn a_spy_that_attacks_is_attacked_back() {
    let mut w = world();
    let (spy, militia) = spy_and_militia(&mut w);
    let victim = w.spawn_kind(P1, UnitKind::Villager, at(59, 60)).unwrap();
    w.issue_attack(P0, spy, victim).unwrap();
    advance(&mut w, 4);
    assert!(w.spy_revealed(spy));
    assert_eq!(w.spies_revealed(), 1);
    advance(&mut w, 6);
    assert!(hp(&w, spy) < 15 || w.unit(spy).is_none());
    assert!(w.unit(militia).is_some());
}

#[test]
fn an_enemy_town_center_reveals_a_spy_in_its_sight_for_as_long_as_it_stays() {
    let mut w = world();
    w.insert_building(
        P1,
        BuildingKind::TownCenter,
        TileRect::from_xywh(60, 60, 4, 4),
        true,
    )
    .unwrap();
    let near = w.spawn_kind(P0, UnitKind::Spy, at(60, 56)).unwrap();
    let far = w.spawn_kind(P0, UnitKind::Spy, at(60, 90)).unwrap();
    advance(&mut w, 2);
    assert!(w.spy_revealed(near));
    assert!(!w.spy_revealed(far));
    // The condition still holds long after ten seconds.
    advance(&mut w, 20);
    if w.unit(near).is_some() {
        assert!(w.spy_revealed(near));
    }
}

#[test]
fn an_enemy_scout_reveals_a_spy_it_sees() {
    let mut w = world();
    let near = w.spawn_kind(P0, UnitKind::Spy, at(40, 40)).unwrap();
    let far = w.spawn_kind(P0, UnitKind::Spy, at(100, 100)).unwrap();
    w.spawn_kind(P1, UnitKind::Scout, at(44, 40)).unwrap();
    advance(&mut w, 2);
    assert!(w.spy_revealed(near));
    assert!(!w.spy_revealed(far));
}

#[test]
fn a_friendly_scout_does_not_reveal_a_spy() {
    let mut w = world();
    let spy = w.spawn_kind(P0, UnitKind::Spy, at(40, 40)).unwrap();
    w.spawn_kind(P0, UnitKind::Scout, at(42, 40)).unwrap();
    advance(&mut w, 3);
    assert!(!w.spy_revealed(spy));
}

#[test]
fn the_reveal_expires_ten_seconds_after_the_last_cause() {
    let mut w = world();
    let spy = w.spawn_kind(P0, UnitKind::Spy, at(60, 60)).unwrap();
    w.reveal_spy(spy);
    advance(&mut w, 9);
    assert!(w.spy_revealed(spy));
    advance(&mut w, 2);
    assert!(!w.spy_revealed(spy));
    assert_eq!(w.spies_revealed(), 1);
}

#[test]
fn a_save_keeps_the_reveal_and_its_remaining_time() {
    let mut w = world();
    let spy = w.spawn_kind(P0, UnitKind::Spy, at(60, 60)).unwrap();
    w.reveal_spy(spy);
    advance(&mut w, 4);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert!(restored.spy_revealed(spy));
    advance(&mut restored, 5);
    assert!(restored.spy_revealed(spy));
    advance(&mut restored, 2);
    assert!(!restored.spy_revealed(spy));
    // A hidden spy stays hidden through a save too.
    let hidden = restored.snapshot([0; 32]).unwrap();
    let mut again = world();
    again.restore_snapshot(&hidden, [0; 32], &|| false).unwrap();
    assert!(!again.spy_revealed(spy));
}

#[test]
fn spy_reveal_keeps_eight_seconds_across_tick_rates() {
    for (from, to) in [(10, 20), (20, 10)] {
        let mut w = world();
        w.set_tick_hz(from);
        let spy = w.spawn_kind(P0, UnitKind::Spy, at(60, 60)).unwrap();
        w.reveal_spy(spy);
        advance(&mut w, 2);
        let snapshot = w.snapshot([0; 32]).unwrap();
        let mut restored = world();
        restored.set_tick_hz(to);
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        assert_eq!(restored.spy_reveal_left(spy), Some(8 * u64::from(to)));
        advance(&mut restored, 8);
        assert!(!restored.spy_revealed(spy));
    }
}

#[test]
fn a_castle_trains_a_spy_for_50_food_and_40_gold() {
    let mut w = world();
    let castle = w
        .insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(60, 60, 4, 4),
            true,
        )
        .unwrap();
    w.insert_building(
        P0,
        BuildingKind::TownCenter,
        TileRect::from_xywh(20, 20, 4, 4),
        true,
    )
    .unwrap();
    let player = w.economy.players.get_mut(&P0).unwrap();
    player.age = Age::Castle;
    player.stockpile = Stockpile {
        food: 100,
        wood: 0,
        gold: 100,
        stone: 0,
    };
    w.issue_train(P0, castle, UnitKind::Spy).unwrap();
    let stock = w.player_economy(P0).unwrap().stockpile;
    assert_eq!((stock.food, stock.gold), (50, 60));
    advance(&mut w, 30);
    assert_eq!(w.economy.spies.records.len(), 1);
}

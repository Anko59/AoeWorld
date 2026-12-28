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

fn kingdoms() -> (GameWorld, EntityId) {
    let mut w = world();
    w.initialize_village(P0, TileCoord::new(18, 22)).unwrap();
    w.initialize_village(P1, TileCoord::new(100, 92)).unwrap();
    let castle = w
        .insert_building(
            P0,
            BuildingKind::Castle,
            TileRect::from_xywh(32, 32, 4, 4),
            true,
        )
        .unwrap();
    for tech in [
        crate::Tech::FeudalAge,
        crate::Tech::CastleAge,
        crate::Tech::ImperialAge,
    ] {
        w.complete_research(P0, tech, &mut Vec::new());
    }
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = 10_000;
    w.declare_stance(P0, P1, crate::DiplomaticStance::Enemy)
        .unwrap();
    (w, castle)
}

fn fight(w: &mut GameWorld) {
    let attacker = w.spawn_militia(P1, at(61, 62)).unwrap();
    let target = w.spawn_militia(P0, at(62, 62)).unwrap();
    w.resolve_hit(
        (attacker, P1),
        target,
        4,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    w.issue_delete(P1, &[attacker]).unwrap();
    w.issue_delete(P0, &[target]).unwrap();
}

fn loaded(w: &GameWorld) -> GameWorld {
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut fresh = GameWorld::new(w.config()).unwrap();
    fresh
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    fresh
}

#[test]
fn spies_need_a_war_recent_damage_and_the_gold_for_the_whole_quote() {
    let (mut w, castle) = kingdoms();
    let buy = |w: &mut GameWorld| w.issue_research(P0, castle, crate::Tech::Spies);
    assert_eq!(w.spies_offer(P0), (0, vec![]));
    assert!(buy(&mut w).is_err());
    fight(&mut w);
    assert_eq!(w.spies_offer(P0), (346, vec![P1]));
    w.spawn_villager(P1, at(95, 94)).unwrap();
    assert_eq!(w.spies_offer(P0), (400, vec![P1]));
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = 399;
    assert!(buy(&mut w).is_err());
    assert_eq!(w.player_economy(P0).unwrap().stockpile.gold, 399);
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = 400;
    buy(&mut w).unwrap();
    assert!(buy(&mut w).is_err());
    let entry = w.building(castle).unwrap().production_queue[0];
    assert_eq!(entry.paid.gold, 400);
    w.issue_cancel_production(P0, castle, entry.id, false)
        .unwrap();
    assert_eq!(w.player_economy(P0).unwrap().stockpile.gold, 400);
    assert!(w.economy.spies.intel.pending.is_empty());
    let mut w = loaded(&w);
    assert_eq!(w.spies_offer(P0), (400, vec![P1]));
    w.tick.0 += 600 * u64::from(w.config.tick_hz);
    assert!(w.at_war(P0, P1));
    assert!(buy(&mut w).is_err());
    fight(&mut w);
    w.declare_stance(P0, P1, crate::DiplomaticStance::Neutral)
        .unwrap();
    assert!(buy(&mut w).is_err());
}

#[test]
fn time_in_the_queue_does_not_disqualify_a_paid_king() {
    let (mut w, castle) = kingdoms();
    fight(&mut w);
    w.tick.0 += 599 * u64::from(w.config.tick_hz);
    w.issue_research(P0, castle, crate::Tech::Spies).unwrap();
    advance(&mut w, 2);
    assert_eq!(w.spies_offer(P0), (0, vec![]));
    assert_eq!(w.spies_marks(P0)[0].0, P1);
}

#[test]
fn spies_follow_only_the_paid_king_through_a_save_then_freeze_fade_and_renew() {
    let (mut w, castle) = kingdoms();
    fight(&mut w);
    w.set_fog_disabled(false);
    w.issue_research(P0, castle, crate::Tech::Spies).unwrap();
    assert!(w.spies_marks(P0).is_empty());
    let mut w = loaded(&w);
    advance(&mut w, 2);
    assert!(!w.has_researched(P0, crate::Tech::Spies));
    let seat = w.king(P1).unwrap().1.unwrap();
    let f = w.building(seat).unwrap().footprint;
    let capital = TileCoord::new(f.min.x + f.width() / 2, f.min.y + f.height() / 2);
    assert_eq!(w.spies_marks(P0), vec![(P1, capital, 100)]);
    assert!(w.spies_marks(P1).is_empty());
    let (king, town) = w.king(P1).unwrap();
    w.issue_ungarrison(P1, town.unwrap(), Some(king)).unwrap();
    w.issue_move(king, at(80, 85)).unwrap();
    advance(&mut w, 8);
    let mut w = loaded(&w);
    advance(&mut w, 5);
    let here = w.unit(king).unwrap().position.tile_floor();
    assert_ne!(here, capital);
    assert_eq!(w.spies_marks(P0), vec![(P1, here, 100)]);
    assert!(!w.unit_visible_to(P0, king));
    advance(&mut w, 165);
    assert_eq!(w.spies_marks(P0)[0].2, 100);
    advance(&mut w, 2);
    let frozen = w.spies_marks(P0)[0].1;
    w.issue_move(king, at(100, 75)).unwrap();
    advance(&mut w, 14);
    assert_eq!(w.spies_marks(P0), vec![(P1, frozen, 50)]);
    assert_ne!(w.unit(king).unwrap().position.tile_floor(), frozen);
    advance(&mut w, 16);
    assert!(w.spies_marks(P0).is_empty());
    w.issue_research(P0, castle, crate::Tech::Spies).unwrap();
    advance(&mut w, 2);
    assert_eq!(w.spies_marks(P0)[0].2, 100);
    assert_eq!(w.economy.spies.intel.kings_found, 2);
}

#[test]
fn the_quote_combines_workforces_and_never_adds_unpaid_kings_to_a_running_order() {
    let (mut w, castle) = kingdoms();
    let third = PlayerId(2);
    w.initialize_village(third, TileCoord::new(97, 19)).unwrap();
    fight(&mut w);
    w.issue_research(P0, castle, crate::Tech::Spies).unwrap();
    w.declare_stance(P0, third, crate::DiplomaticStance::Enemy)
        .unwrap();
    let a = w.spawn_militia(P0, at(61, 58)).unwrap();
    let b = w.spawn_militia(third, at(62, 58)).unwrap();
    w.resolve_hit((a, P0), b, 4, 0, crate::DamageKind::Melee, &mut Vec::new());
    w.issue_delete(P0, &[a]).unwrap();
    w.issue_delete(third, &[b]).unwrap();
    advance(&mut w, 2);
    assert_eq!(w.spies_offer(P0), (489, vec![P1, third]));
    assert_eq!(w.spies_marks(P0).len(), 1);
    assert_eq!(w.spies_marks(P0)[0].0, P1);
    w.issue_research(P0, castle, crate::Tech::Spies).unwrap();
    advance(&mut w, 2);
    assert_eq!(w.spies_marks(P0).len(), 2);
    w.agree_truce(P0, P1, 200).unwrap();
    advance(&mut w, 1);
    let restored = loaded(&w);
    assert_eq!(restored.spies_offer(P0), (346, vec![third]));
    assert_eq!(restored.spies_marks(P0).len(), 1);
    assert_eq!(restored.spies_marks(P0)[0].0, third);
}

#[test]
fn destroying_the_researching_castle_drops_the_pending_order_even_through_a_save() {
    let (mut w, castle) = kingdoms();
    fight(&mut w);
    w.issue_research(P0, castle, crate::Tech::Spies).unwrap();
    w.issue_delete(P0, &[castle]).unwrap();
    assert_eq!(w.spies_offer(P0), (0, vec![]));
    assert!(w.economy.spies.intel.pending.is_empty());
    let mut w = loaded(&w);
    advance(&mut w, 2);
    assert!(w.spies_marks(P0).is_empty());
}

#[test]
fn spies_prices_remain_payable_at_large_sizes() {
    for (count, gold) in [
        (0, 200),
        (1, 200),
        (100, 2000),
        (1_000, 6324),
        (10_000, 20000),
    ] {
        assert_eq!(super::kings::price(count), gold);
    }
}

#[test]
fn hostile_damage_alone_does_not_name_an_unseen_king() {
    let (mut w, _) = kingdoms();
    w.set_fog_disabled(false);
    let third = PlayerId(2);
    w.initialize_village(third, TileCoord::new(97, 19)).unwrap();
    w.diplomacy.record_hostile_damage(third, P0, w.tick.0);
    assert!(w.at_war(P0, third));
    assert!(!w.has_met(P0, third));
    assert_eq!(w.spies_offer(P0), (0, vec![]));
    w.introduce(P0, third);
    assert_eq!(w.spies_offer(P0), (346, vec![third]));
}

use super::*;
use crate::{OrderIssuer, UnitKind};
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

#[test]
fn pursuit_keeps_a_valid_firing_contact_when_the_target_changes_tile() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 50)).unwrap();
    let actor = w.spawn_kind(PlayerId(0), UnitKind::Archer, at(20)).unwrap();
    let range = crate::game_world::navy::attack_range(&w.unit_stats(actor).unwrap());
    let tiles = i32::try_from(range / 1024).unwrap();
    let start = 23 + tiles;
    let target = w.spawn_militia(PlayerId(1), at(start)).unwrap();
    w.issue_attack(PlayerId(0), actor, target).unwrap();
    let old = w.movement_order(actor).unwrap();
    let index = w.lookup[&actor];
    assert!(!w.waiting_for_route(index));
    let before = w.order_demand()[OrderIssuer::Automation as usize];
    w.units[w.lookup[&target]].state.position = at(start - 1);
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    assert!(goal.distance_squared(old.destination) <= range * range);
    assert!(goal.distance_squared(w.unit(actor).unwrap().position) > range * range);
    w.combat.attackers.get_mut(&actor).unwrap().repath_tick = 0;
    let attacker = w.combat.attackers[&actor];
    w.approach(actor, index, attacker, goal, w.tick.0, &mut Vec::new());
    assert_eq!(
        w.order_demand()[OrderIssuer::Automation as usize].orders,
        before.orders
    );
    assert_eq!(
        w.movement_order(actor).unwrap().destination,
        old.destination
    );
    w.units[w.lookup[&target]].state.position = at(start + tiles + 2);
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    assert!(goal.distance_squared(old.destination) > range * range);
    w.combat.attackers.get_mut(&actor).unwrap().repath_tick = 0;
    let attacker = w.combat.attackers[&actor];
    w.approach(actor, index, attacker, goal, w.tick.0, &mut Vec::new());
    assert!(w.order_demand()[OrderIssuer::Automation as usize].orders > before.orders);
    assert_ne!(
        w.movement_order(actor).unwrap().destination,
        old.destination
    );
}

#[test]
fn a_waiting_soldier_releases_a_target_killed_earlier_in_the_same_tick() {
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 50)).unwrap();
    let first = w.spawn_militia(own, at(20)).unwrap();
    let waiting = w.spawn_militia(own, at(22)).unwrap();
    let target = w.spawn_militia(enemy, at(21)).unwrap();
    w.issue_stance(enemy, &[target], aoe_core::CombatStance::NoAttack)
        .unwrap();
    w.issue_attack(own, first, target).unwrap();
    w.issue_attack(own, waiting, target).unwrap();
    w.advance_combat(&mut Vec::new());
    w.tick.0 += 1;
    w.set_weapon_cooldown(w.lookup[&first], 0);
    w.units[w.lookup[&target]].state.hp = 1;
    assert!(w.between_blows(waiting, &w.combat.attackers[&waiting]));
    w.advance_combat(&mut Vec::new());
    assert_eq!(w.unit(target).unwrap().hp, 0);
    assert_eq!(w.unit(waiting).unwrap().attack_target, None);
    assert!(!w.combat.attackers.contains_key(&waiting));
}

#[test]
fn an_unwatched_chase_rechecks_the_route_on_the_normal_clock() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w.set_human_seats(&[PlayerId(5)]);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let actor = w.spawn_militia(PlayerId(0), at(100)).unwrap();
    let target = w.spawn_militia(PlayerId(1), at(106)).unwrap();
    w.issue_move(target, at(115)).unwrap();
    w.issue_attack(PlayerId(0), actor, target).unwrap();
    let index = w.lookup[&actor];
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    assert!(!w.waiting_for_route(index));
    let step = w.repath_ticks();
    let fixed = Goal::Building(TileRect::from_xywh(106, 100, 2, 2));
    assert_eq!(w.approach_period(PlayerId(0), at(100), fixed), 3 * step);
    assert_eq!(w.approach_period(PlayerId(5), at(100), fixed), step);
    // A unit can also start moving just after this search.
    assert_eq!(w.approach_period(PlayerId(0), at(100), goal), step);
    w.combat.attackers.get_mut(&actor).unwrap().repath_tick = 0;
    let attacker = w.combat.attackers[&actor];
    w.approach(actor, index, attacker, goal, w.tick.0, &mut Vec::new());
    let next = w.combat.attackers[&actor].repath_tick;
    assert_eq!(next, w.tick.0 + step);
}

/// Two militia of opposing players `gap` tiles apart, each ordered onto the
/// other, with a human seat that looks at them or far away.
fn duel(gap: i32, watched: bool) -> GameWorld {
    let seat = PlayerId(5);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let a = w.spawn_militia(PlayerId(0), at(100)).unwrap();
    let b = w.spawn_militia(PlayerId(1), at(100 + gap)).unwrap();
    let centre = if watched { 100 } else { 220 };
    w.set_human_seats(&[seat]);
    w.set_human_views(&[crate::HumanView {
        player: seat,
        region: aoe_core::TileRect::from_xywh(centre - 16, centre - 10, 32, 20),
        unit_zoom: true,
    }]);
    w.issue_attack(PlayerId(0), a, b).unwrap();
    w.issue_attack(PlayerId(1), b, a).unwrap();
    w
}

#[test]
fn combat_visits_count_steps_checks_and_round_members() {
    // Watched and apart: both fighters are stepped and both are checked for
    // contact (found out of it), nobody is in a round.
    let mut w = duel(10, true);
    w.advance();
    let stats = w.combat_stats();
    assert_eq!((stats.attackers, stats.contact_checks), (2, 2));
    assert_eq!(stats.round_members, 0);
    assert_eq!(stats.combat_visits(), 4);

    // Unwatched and touching: the first tick checks both and folds them, so
    // neither is stepped.
    let mut w = duel(1, false);
    w.advance();
    let stats = w.combat_stats();
    assert_eq!((stats.attackers, stats.contact_checks), (0, 2));
    assert_eq!(w.held_battle_totals().0, 1);
    // A held battle is not scanned again; its round counts both members once.
    let mut rounds = Vec::new();
    for _ in 0..60 {
        w.advance();
        let stats = w.combat_stats();
        if stats.round_members > 0 {
            rounds.push(stats);
        }
    }
    assert!(!rounds.is_empty(), "the held battle resolved no round");
    for stats in rounds {
        assert_eq!(stats.round_members, 2);
        assert_eq!((stats.attackers, stats.contact_checks), (0, 0));
        assert_eq!(stats.combat_visits(), 2);
    }
}

#[test]
fn an_explicit_melee_attack_strikes_in_reach_while_finishing_its_approach() {
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 50)).unwrap();
    let actor = w.spawn_militia(own, at(20)).unwrap();
    let target = w.spawn_militia(enemy, at(23)).unwrap();
    w.issue_stance(enemy, &[target], aoe_core::CombatStance::NoAttack)
        .unwrap();
    w.issue_attack(own, actor, target).unwrap();
    let order = w.movement_order(actor).unwrap();
    assert!(order.destination.x > at(21).x);

    // The enemy comes into reach before the attacker's old contact slot does.
    w.units[w.lookup[&target]].state.position = at(21);
    w.advance_combat(&mut Vec::new());

    assert_eq!(w.unit(target).unwrap().last_hit.unwrap().attacker, actor);
    assert_eq!(
        w.movement_order(actor).unwrap().destination,
        order.destination
    );
}

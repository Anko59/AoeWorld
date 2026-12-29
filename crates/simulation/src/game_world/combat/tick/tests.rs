use super::*;

use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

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
    assert!(
        w.between_blows(
            &w.read_attack(waiting, &w.combat.attackers[&waiting])
                .unwrap(),
            &w.combat.attackers[&waiting]
        )
    );
    w.advance_combat(&mut Vec::new());
    assert_eq!(w.unit(target).unwrap().hp, 0);
    assert_eq!(w.unit(waiting).unwrap().attack_target, None);
    assert!(!w.combat.attackers.contains_key(&waiting));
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

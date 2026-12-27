use super::*;
use crate::UnitKind;
use aoe_core::{PlayerId, TileCoord, WorldConfig, WorldPosition};

/// A Militia sent at somebody far away, with two enemies beside it; the first
/// one named is the nearer.
fn beset() -> (GameWorld, EntityId, [EntityId; 2]) {
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let centre = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    let mut spawn = |player, x, y| {
        let at = WorldPosition::new(centre.x + x, centre.y + y);
        w.spawn_kind(PlayerId(player), UnitKind::Militia, at)
            .unwrap()
    };
    let actor = spawn(0, 0, 0);
    let distant = spawn(1, 10 * 1024, 0);
    let beside = [spawn(1, -420, 0), spawn(1, 0, 440)];
    w.begin_autonomous_attack(actor, distant, centre);
    (w, actor, beside)
}

fn refresh(w: &mut GameWorld, actor: EntityId, looked: Option<ContactLook>) -> EntityId {
    let attacker = w.combat.attackers[&actor];
    let goal = w.attack_order_goal(attacker.target, PlayerId(0), true);
    let stats = w.unit_stats(actor).unwrap();
    let index = w.lookup[&actor];
    w.refresh_contact_target(index, attacker, goal, &stats, looked, &mut Vec::new())
        .target
}

#[test]
fn a_look_on_a_worker_gives_what_the_fighter_would_find_itself() {
    let (mut alone, actor, [near, _]) = beset();
    let (mut told, _, _) = beset();
    let look = told.look_for_contact(actor, &told.combat.attackers[&actor]);
    assert_eq!(look.and_then(|look| look.target), Some(near));
    assert_eq!(refresh(&mut alone, actor, None), near);
    assert_eq!(refresh(&mut told, actor, look), near);
    assert_eq!(
        alone.combat.stats.targeting_scanned,
        told.combat.stats.targeting_scanned
    );
    assert_eq!(alone.canonical_hash(), told.canonical_hash());
}

#[test]
fn an_enemy_killed_since_the_look_is_replaced_by_the_next_one() {
    let (mut w, actor, [near, next]) = beset();
    let look = w.look_for_contact(actor, &w.combat.attackers[&actor]);
    assert_eq!(look.and_then(|look| look.target), Some(near));
    let index = w.lookup[&near];
    w.units[index].state.hp = 0;
    assert_eq!(refresh(&mut w, actor, look), next);
}

/// A Militia after a distant enemy, another enemy a tile to his left, held up
/// for `ticks`; with a comrade before that one if `shut`.
fn held_up(ticks: u16, ordered: bool, shut: bool) -> (GameWorld, EntityId, [EntityId; 2]) {
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let centre = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    let mut spawn = |player, x, y| {
        let at = WorldPosition::new(centre.x + x, centre.y + y);
        w.spawn_kind(PlayerId(player), UnitKind::Militia, at)
            .unwrap()
    };
    let actor = spawn(0, 0, 0);
    let distant = spawn(1, 5 * 1024, 0);
    let beside = spawn(1, -1300, 0);
    if shut {
        for y in [-450, 0, 450] {
            spawn(0, -650, y);
        }
    }
    if ordered {
        w.issue_attack(PlayerId(0), actor, distant).unwrap();
    } else {
        w.begin_autonomous_attack(actor, distant, centre);
    }
    let index = w.lookup[&actor];
    for _ in 0..ticks {
        w.record_obstruction_towards(index, WorldPosition::new(centre.x + 4600, centre.y));
        w.tick.0 += 1;
    }
    (w, actor, [distant, beside])
}

#[test]
fn a_fighter_held_up_takes_the_enemy_he_can_walk_up_to() {
    let target_of = |ticks, ordered, shut| {
        let (mut w, actor, enemies) = held_up(ticks, ordered, shut);
        let attacker = w.combat.attackers[&actor];
        let index = w.lookup[&actor];
        let turned = w.turn_to_reachable_enemy(index, attacker, &mut Vec::new());
        assert_eq!(w.unit(actor).unwrap().attack_target, Some(turned.target));
        enemies.iter().position(|&id| id == turned.target)
    };
    let step = GameWorld::new(WorldConfig::default())
        .unwrap()
        .config
        .reference_ticks_per_tick();
    let long = (2 * PASS_AFTER_TICKS).div_ceil(step);
    assert_eq!(target_of(long, false, false), Some(1));
    assert_eq!(target_of(long - 1, false, false), Some(0), "a short wait");
    assert_eq!(target_of(long, true, false), Some(0), "an ordered attack");
    assert_eq!(
        target_of(long, false, true),
        Some(0),
        "a comrade before him"
    );
}

/// Six tiles behind him is the place he defends: the enemy on his other side
/// is too far from it, though a step from him.
#[test]
fn a_defender_held_up_takes_nobody_he_would_leave_alone_from_his_place() {
    let turned = |away| {
        let (mut w, actor, [distant, beside]) = held_up(200, false, false);
        let index = w.lookup[&actor];
        let at = w.units[index].state.position;
        w.units[index].state.stance = aoe_core::CombatStance::Defensive;
        let place = WorldPosition::new(at.x + away, at.y);
        w.combat.attackers.get_mut(&actor).unwrap().origin = Some(place);
        let attacker = w.combat.attackers[&actor];
        let target = w
            .turn_to_reachable_enemy(index, attacker, &mut Vec::new())
            .target;
        assert!([distant, beside].contains(&target));
        target == beside
    };
    assert!(turned(0));
    assert!(!turned(6 * 1024));
}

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

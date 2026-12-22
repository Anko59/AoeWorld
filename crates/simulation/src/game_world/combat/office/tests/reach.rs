//! Contact is local even when a battle covers a large area.
use super::{at, look};
use crate::{BuildingKind, GameWorld};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

fn field() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    look(&mut w, false);
    w
}

#[test]
fn the_front_cannot_put_a_distant_tail_into_battle() {
    let mut w = field();
    let front = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let tail = w.spawn_militia(PlayerId(0), at(232, 100)).unwrap();
    let enemy = w.spawn_militia(PlayerId(1), at(102, 100)).unwrap();
    assert!(!w.hold_group_clash(&[front, tail]));
    assert!(!w.combat.held.holds(tail));
    assert!(w.combat.attackers.is_empty());
    assert!(w.hold_group_clash(&[front]));
    assert!(w.combat.held.holds(enemy));
}

#[test]
fn a_new_wall_breaks_an_approach_before_the_next_blow() {
    let mut w = field();
    let us = PlayerId(0);
    let a = w.spawn_militia(us, at(100, 100)).unwrap();
    let b = w.spawn_militia(PlayerId(1), at(106, 100)).unwrap();
    assert!(w.hold_group_clash(&[a]));
    let hp = w.unit(b).unwrap().hp;
    w.insert_building(
        us,
        BuildingKind::House,
        TileRect::from_xywh(103, 99, 2, 2),
        true,
    )
    .unwrap();
    assert!(!w.in_contact(a, b));
    resolve(&mut w);
    assert!(!w.combat.held.holds(a));
    assert_eq!(w.unit(b).unwrap().hp, hp);
    assert!(!w.hold_group_clash(&[a]));
}

#[test]
fn a_replacement_in_the_same_battle_still_needs_a_clear_approach() {
    for x in [106, 232] {
        let mut w = field();
        let us = PlayerId(0);
        let them = PlayerId(1);
        let fighter = w.spawn_militia(us, at(100, 100)).unwrap();
        let fallen = w.spawn_militia(them, at(101, 100)).unwrap();
        let other = w.spawn_militia(them, at(x, 100)).unwrap();
        // Another local fight belongs to the same aggregate. Its villager
        // is a target only, so the far soldier should take no damage.
        let worker = w.spawn_villager(us, at(x + 1, 100)).unwrap();
        assert!(w.hold_clash(&[fighter, worker], &[fallen, other]));
        assert_eq!(w.unit(fighter).unwrap().attack_target, Some(fallen));
        let hp = w.unit(other).unwrap().hp;
        if x == 106 {
            w.insert_building(
                us,
                BuildingKind::House,
                TileRect::from_xywh(103, 99, 2, 2),
                true,
            )
            .unwrap();
        }
        let i = w.lookup[&fallen];
        w.units[i].state.hp = 0;
        resolve(&mut w);
        assert!(!w.combat.held.holds(fighter));
        assert_eq!(w.unit(other).unwrap().hp, hp);
    }
}

fn resolve(w: &mut GameWorld) {
    // Let both the ordinary approach and the weapon clock mature.
    let period = w.config.ticks(super::super::ROUND_TICKS);
    for tick in 1..=period {
        w.tick.0 = 200 * period + tick;
        w.resolve_due_rounds(&mut Vec::new());
    }
}

#[test]
fn a_clear_approach_pays_the_walk_once_even_though_the_units_stay_in_place() {
    let mut w = field();
    let a = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let b = w.spawn_militia(PlayerId(1), at(106, 100)).unwrap();
    assert!(w.hold_group_clash(&[a]));
    let hp = w.unit(b).unwrap().hp;
    let key = w.combat.held.members[&a];
    let due = w.combat.held.battles[&key].members[&a].from;
    assert!(due > 0);
    for tick in 1..due {
        w.tick.0 = tick;
        w.resolve_due_rounds(&mut Vec::new());
    }
    assert_eq!(w.unit(b).unwrap().hp, hp);
    let period = w.config.ticks(super::super::ROUND_TICKS);
    for tick in due..due + period {
        w.tick.0 = tick;
        w.resolve_due_rounds(&mut Vec::new());
    }
    assert!(w.unit(b).unwrap().hp < hp);
    assert_eq!(w.unit(a).unwrap().position, at(100, 100));
    assert_eq!(w.unit(b).unwrap().position, at(106, 100));
}

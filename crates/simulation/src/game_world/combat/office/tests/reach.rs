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
fn the_front_fights_while_a_distant_tail_marches_on() {
    let mut w = field();
    let front = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let tail = w.spawn_militia(PlayerId(0), at(232, 100)).unwrap();
    let enemy = w.spawn_militia(PlayerId(1), at(102, 100)).unwrap();
    assert!(w.hold_group_clash(&[front, tail]));
    assert!(w.combat.held.holds(front) && w.combat.held.holds(enemy));
    assert_eq!(w.unit(enemy).unwrap().attack_target, Some(front));
    assert!(!w.combat.held.holds(tail));
    assert_eq!(w.unit(tail).unwrap().attack_target, None);
}

#[test]
fn nobody_turns_to_an_enemy_who_has_to_walk_round_a_wall() {
    let mut w = field();
    let (us, them) = (PlayerId(0), PlayerId(1));
    let bow = w
        .spawn_kind(us, crate::UnitKind::Arbalester, at(100, 100))
        .unwrap();
    let behind = w.spawn_militia(them, at(103, 100)).unwrap();
    let open = w.spawn_militia(them, at(100, 105)).unwrap();
    let wall = TileRect::from_xywh(101, 99, 2, 2);
    w.insert_building(us, BuildingKind::House, wall, true)
        .unwrap();
    assert!(w.hold_clash(&[bow], &[behind, open]));
    assert_eq!(w.unit(bow).unwrap().attack_target, Some(open));
    assert_eq!(w.unit(open).unwrap().attack_target, Some(bow));
    assert!(!w.combat.held.holds(behind));
    assert_eq!(w.unit(behind).unwrap().attack_target, None);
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

fn resolve(w: &mut GameWorld) {
    // Let both the ordinary approach and the weapon clock mature.
    let period = w.config.ticks(super::super::ROUND_TICKS);
    for tick in 1..=period {
        w.tick.0 = 200 * period + tick;
        w.resolve_due_rounds(&mut Vec::new());
    }
}

#[test]
fn the_distant_shots_and_building_strike_from_world_eleven_cannot_land() {
    use crate::UnitKind;
    // Keep the relative tiles of the two archers in the first save
    // and the hussar in the second. Even full vision is not enough.
    for (kind, start, x, y) in [
        (UnitKind::Arbalester, 384, 31, 24),
        (UnitKind::Crossbowman, 40, 146, 168),
        (UnitKind::Hussar, 40, 88, 59),
    ] {
        let mut w = GameWorld::new(WorldConfig::new(512, 512, Seed(7)).unwrap()).unwrap();
        w.set_fog_disabled(true);
        look(&mut w, false);
        let (us, them) = (PlayerId(0), PlayerId(1));
        let fighter = w.spawn_kind(us, kind, at(start, 80)).unwrap();
        let fallen = w.spawn_villager(them, at(start + 1, 80)).unwrap();
        let other = if kind == UnitKind::Hussar {
            w.insert_building(
                them,
                BuildingKind::House,
                TileRect::from_xywh(x, y, 2, 2),
                true,
            )
            .unwrap()
        } else {
            w.spawn_militia(them, at(x, y)).unwrap()
        };
        let worker = w.spawn_villager(us, at(x - 1, y)).unwrap();
        let hp = w.quarters_left(other);
        w.issue_attack_in_combat_phase(us, fighter, other).unwrap();
        // The clash goes on without the one whose target is out of reach.
        w.hold_clash(&[fighter, worker], &[fallen, other]);
        assert!(!w.combat.held.holds(fighter));
        // A legal clash cannot reach the same target by switching
        // after the death of a nearby opponent either.
        w.issue_attack_in_combat_phase(us, fighter, fallen).unwrap();
        assert!(w.hold_clash(&[fighter, worker], &[fallen, other]));
        let i = w.lookup[&fallen];
        w.units[i].state.hp = 0;
        resolve(&mut w);
        assert!(!w.combat.held.holds(fighter));
        assert_eq!(w.quarters_left(other), hp);
    }
}

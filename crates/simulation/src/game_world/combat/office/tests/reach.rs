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

/// Between two rounds many targets have fallen: who arrives then strikes a
/// fighter whose own enemy is dead all the same.
#[test]
fn a_fighter_whose_enemy_just_fell_can_be_struck_by_who_arrives() {
    let mut w = field();
    let fallen = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let foe = w.spawn_militia(PlayerId(1), at(101, 100)).unwrap();
    assert!(w.hold_clash(&[fallen], &[foe]));
    let i = w.lookup[&fallen];
    w.units[i].state.hp = 0;
    let next = w.spawn_militia(PlayerId(0), at(103, 100)).unwrap();
    assert!(w.hold_group_clash(&[next]));
    assert_eq!(w.unit(next).unwrap().attack_target, Some(foe));
    assert!(w.combat.held.holds(next) && w.combat.held.holds(foe));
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

#[test]
fn a_new_enemy_ten_tiles_away_cannot_take_the_old_targets_blow() {
    for during in [false, true] {
        let mut w = field();
        let fighter = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
        let fallen = w.spawn_villager(PlayerId(1), at(101, 100)).unwrap();
        let next = w.spawn_villager(PlayerId(1), at(110, 100)).unwrap();
        let hp = w.unit(next).unwrap().hp;
        assert!(w.hold_clash(&[fighter], &[fallen, next]));
        assert_eq!(w.unit(fighter).unwrap().attack_target, Some(fallen));
        let i = w.lookup[&fallen];
        let key = w.combat.held.members[&fighter];
        let period = w.config.ticks(super::super::ROUND_TICKS);
        if during {
            // Enough banked strikes to kill the first target with plenty
            // left over. Only the first one can land at this position.
            w.units[i].state.hp = 1;
            resolve(&mut w);
        } else {
            // The first target died just before this round.
            w.tick.0 = 1;
            w.kill_unit(i);
            for tick in 1..=period {
                w.tick.0 = tick;
                w.resolve_due_rounds(&mut Vec::new());
            }
        }
        assert_eq!(w.unit(fallen).unwrap().hp, 0);
        assert_eq!(w.unit(fighter).unwrap().attack_target, Some(next));
        let due = w.combat.held.battles[&key].members[&fighter].from;
        assert!(due > w.tick.0 + period);
        for tick in w.tick.0 + 1..due {
            w.tick.0 = tick;
            w.resolve_due_rounds(&mut Vec::new());
        }
        assert_eq!(w.unit(next).unwrap().hp, hp);
        for tick in due..due + period {
            w.tick.0 = tick;
            w.resolve_due_rounds(&mut Vec::new());
        }
        assert!(w.unit(next).unwrap().hp < hp);
    }
}

#[test]
fn an_idle_ram_can_be_a_target_in_a_group_clash() {
    for kind in [
        crate::UnitKind::BatteringRam,
        crate::UnitKind::CappedRam,
        crate::UnitKind::SiegeRam,
    ] {
        let mut w = field();
        let fighter = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
        let ram = w.spawn_kind(PlayerId(0), kind, at(101, 100)).unwrap();
        let foe = w.spawn_militia(PlayerId(1), at(102, 100)).unwrap();
        assert!(w.hold_group_clash(&[fighter, ram]));
        assert!(w.combat.held.holds(ram));
        assert_eq!(w.unit(foe).unwrap().attack_target, Some(ram));
        assert_eq!(w.unit(fighter).unwrap().attack_target, Some(foe));
        assert_eq!(w.unit(ram).unwrap().attack_target, None);
    }
}

#[test]
fn a_clear_shot_cannot_pull_the_other_fighter_back_through_a_wall() {
    let mut w = field();
    let bow = w
        .spawn_kind(PlayerId(0), crate::UnitKind::Arbalester, at(100, 100))
        .unwrap();
    let sword = w.spawn_militia(PlayerId(1), at(104, 100)).unwrap();
    assert!(w.hold_clash(&[bow], &[sword]));
    w.insert_building(
        PlayerId(0),
        BuildingKind::House,
        TileRect::from_xywh(101, 99, 2, 2),
        true,
    )
    .unwrap();
    resolve(&mut w);
    assert!(!w.combat.held.holds(sword));
    assert!(w.in_contact(bow, sword));
    assert!(!w.in_contact(sword, bow));
    w.tick.0 += 1;
    w.advance_held_battles(&mut Vec::new());
    assert!(!w.combat.held.holds(sword));
    assert!(!w.hold_group_clash(&[bow]));
    assert_eq!(w.unit(sword).unwrap().attack_target, Some(bow));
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

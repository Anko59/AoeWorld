//! A ring is square, but the weapon chooses by distance.
use super::{at, look};
use crate::{BuildingKind, GameWorld};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

#[test]
fn the_next_ring_can_beat_a_corner_and_a_nearby_building() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    let player = PlayerId(0);
    let theirs = PlayerId(1);
    let origin = at(100, 100);
    let ours = world.spawn_militia(player, origin).unwrap();
    let corner = world.spawn_militia(theirs, at(127, 127)).unwrap();
    let edge = world.spawn_militia(theirs, at(128, 100)).unwrap();
    let tied = world.spawn_militia(theirs, at(100, 128)).unwrap();
    let house = world
        .insert_building(
            theirs,
            BuildingKind::House,
            TileRect::from_xywh(104, 104, 2, 2),
            true,
        )
        .unwrap();
    let members = [corner, edge, tied, house];
    // Make one battle from four local fights. No soldier should have
    // to approach across the entire field to get into the index.
    world.issue_attack(player, ours, house).unwrap();
    let mut side = vec![ours];
    for p in [at(126, 127), at(127, 100), at(100, 127)] {
        side.push(world.spawn_villager(player, p).unwrap());
    }
    assert!(world.hold_clash(&side, &members));
    let battle = *world.combat.held.members.get(&ours).unwrap();
    let field = world.battle_field(battle);
    assert_eq!(world.field_enemy(&field, player, origin, false), Some(edge));
    assert_eq!(world.field_enemy(&field, player, origin, true), Some(house));
    // The same index serves the next blows. A casualty cannot win a tie.
    for fallen in [edge, tied, corner] {
        let index = world.lookup[&fallen];
        world.units[index].state.hp = 0;
        for ram in [false, true] {
            assert_eq!(
                world.field_enemy(&field, player, origin, ram),
                world.nearest_enemy(player, origin, &members, ram)
            );
        }
    }
}

#[test]
fn a_released_ram_cannot_draw_a_blow_away_from_a_remaining_soldier() {
    for ram_first in [true, false] {
        let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
        world.set_fog_disabled(true);
        look(&mut world, false);
        let ours = PlayerId(0);
        let theirs = PlayerId(1);
        let spawn_ram = |world: &mut GameWorld| {
            world
                .spawn_kind(theirs, crate::UnitKind::BatteringRam, at(103, 100))
                .unwrap()
        };
        let (ram, attacker) = if ram_first {
            (
                spawn_ram(&mut world),
                world.spawn_militia(ours, at(100, 100)).unwrap(),
            )
        } else {
            let attacker = world.spawn_militia(ours, at(100, 100)).unwrap();
            (spawn_ram(&mut world), attacker)
        };
        let fallen = world.spawn_militia(theirs, at(101, 100)).unwrap();
        let other = world.spawn_militia(theirs, at(106, 100)).unwrap();
        let house = world
            .insert_building(
                ours,
                BuildingKind::House,
                TileRect::from_xywh(103, 102, 2, 2),
                true,
            )
            .unwrap();
        world.issue_attack(theirs, ram, house).unwrap();
        assert!(world.hold_clash(&[attacker, house], &[ram, fallen, other]));
        assert_eq!(world.unit(attacker).unwrap().attack_target, Some(fallen));
        let hp = world.unit(ram).unwrap().hp;
        let before = world.unit(other).unwrap().hp;
        // The last building and the nearest soldier fall before the round.
        world.remove_building(house);
        let index = world.lookup[&fallen];
        world.units[index].state.hp = 0;
        let period = world.config.ticks(super::super::ROUND_TICKS);
        for tick in 1..=period {
            world.tick.0 = 3 * period + tick;
            world.resolve_due_rounds(&mut Vec::new());
        }
        assert!(!world.combat.held.members.contains_key(&ram));
        assert_eq!(world.unit(ram).unwrap().hp, hp);
        assert_eq!(world.unit(attacker).unwrap().attack_target, Some(other));
        assert!(world.unit(other).unwrap().hp < before);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn replacing_interleaved_casualties_keeps_the_same_fighters_and_targets_at_every_width() {
    use crate::UnitKind::{Archer, Knight};
    let round = || {
        let (mut world, [ours, theirs]) = super::armies([&[(Archer, 24)], &[(Knight, 8)]], 2);
        look(&mut world, false);
        assert!(world.hold_clash(&ours, &theirs));
        // Three ranks of eight archers. Each starts on the knight straight
        // ahead. Remove alternate knights, leaving gaps in every rank.
        for (i, &id) in ours.iter().enumerate() {
            assert_eq!(world.unit(id).unwrap().attack_target, Some(theirs[i % 8]));
        }
        for &fallen in theirs.iter().step_by(2) {
            let at = world.lookup[&fallen];
            world.units[at].state.hp = 0;
        }
        let mut changed = Vec::new();
        for tick in 1..=world.config.ticks(super::super::ROUND_TICKS) {
            world.tick.0 = tick;
            world.resolve_due_rounds(&mut changed);
        }
        for (i, &id) in ours.iter().enumerate() {
            let target = world.unit(id).unwrap().attack_target.unwrap();
            if i % 2 == 0 {
                assert!(
                    theirs
                        .iter()
                        .skip(1)
                        .step_by(2)
                        .any(|&knight| knight == target)
                );
            } else {
                assert_eq!(target, theirs[i % 8]);
            }
        }
        (world.canonical_hash(), changed)
    };
    let run = |width| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(width)
            .build()
            .unwrap()
            .install(round)
    };
    let expected = run(1);
    for width in [2, 4, 12] {
        assert_eq!(run(width), expected, "{width} workers");
    }
}

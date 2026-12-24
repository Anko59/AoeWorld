//! Held positions are not the distances that fighters still owe.
use super::{at, look};
use crate::GameWorld;
use crate::game_world::snapshot::SavedWork;
use aoe_core::{PlayerId, Seed, WorldConfig};

#[derive(Clone, Copy)]
enum Contact {
    Clear,
    Walled,
    Distant,
}

fn resume_battle(neighbours: bool, contact: Contact) -> (SavedWork, SavedWork) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    let us = PlayerId(0);
    let them = PlayerId(1);
    // A paid approach across open ground. The pair is recorded first,
    // before either neighbour can establish a contact.
    let a = world.spawn_militia(us, at(96, 96)).unwrap();
    let b = world.spawn_militia(them, at(106, 96)).unwrap();
    world.issue_attack_in_combat_phase(us, a, b).unwrap();
    let partner = if neighbours {
        let c = world.spawn_militia(them, at(97, 96)).unwrap();
        let d = world.spawn_militia(us, at(105, 96)).unwrap();
        world.issue_attack_in_combat_phase(them, c, a).unwrap();
        world.issue_attack_in_combat_phase(us, d, b).unwrap();
        world.issue_attack_in_combat_phase(them, b, d).unwrap();
        assert!(world.hold_clash(&[a, d], &[b, c]));
        Some(d)
    } else {
        assert!(world.hold_clash(&[a], &[b]));
        None
    };
    assert!(world.in_contact(a, b));
    let held = &mut world.combat.held;
    let key = held.members[&a];
    let member = held
        .battles
        .get_mut(&key)
        .unwrap()
        .members
        .get_mut(&a)
        .unwrap();
    // The approach is paid and the weapon has one tick toward its next blow.
    member.from = world.tick.0;
    member.charge = 1;
    let before = world.saved_engagement(a);
    assert!(matches!(before, SavedWork::Engaged(_)));
    if matches!(contact, Contact::Walled) {
        world
            .insert_building(
                us,
                crate::BuildingKind::House,
                aoe_core::TileRect::from_xywh(100, 95, 2, 2),
                true,
            )
            .unwrap();
        assert!(!world.in_contact(a, b));
    }
    let mut snapshot = world.snapshot([0; 32]).unwrap();
    if matches!(contact, Contact::Distant) {
        // Keep both local fights and the saved clock, but move the second
        // contact to the opposite corner of the same 16-tile battle square.
        for record in &mut snapshot.units {
            if record.unit.id == b {
                record.unit.position = at(111, 111);
            } else if Some(record.unit.id) == partner {
                record.unit.position = at(110, 111);
            }
        }
    }
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored.set_fog_disabled(true);
    look(&mut restored, false);
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored.combat.held.holds(a),
        matches!(contact, Contact::Clear)
    );
    (before, restored.saved_engagement(a))
}

#[test]
fn the_clock_of_a_replacement_target_survives_when_both_rejoin_the_same_battle() {
    for neighbours in [false, true] {
        let (before, after) = resume_battle(neighbours, Contact::Clear);
        assert_eq!(before, after);
    }
}

#[test]
fn a_saved_clock_alone_cannot_start_a_distant_battle() {
    for neighbours in [false, true] {
        for contact in [Contact::Distant, Contact::Walled] {
            let (_, after) = resume_battle(neighbours, contact);
            assert_eq!(after, SavedWork::Idle);
        }
    }
}

#[test]
fn another_armys_file_does_not_change_a_players_fights() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    look(&mut world, false);
    let us = super::SEAT;
    let soldier = world.spawn_militia(us, at(100, 100)).unwrap();
    let town = world
        .place_town_center(us, aoe_core::TileCoord::new(80, 80))
        .unwrap();
    let other = world.spawn_militia(PlayerId(1), at(140, 140)).unwrap();
    let check = |world: &GameWorld| {
        assert!(!world.holdable(soldier));
        assert!(!world.holdable(town));
        assert!(world.holdable(other));
    };
    check(&world);
    world.enlist(other, 2).unwrap();
    check(&world);
    world.deploy_file(other);
    check(&world);
}

/// Being eligible for a held battle does not delegate the choice of a
/// distant attack position. A player's exact order still checks the route.
#[test]
fn an_unwatched_player_file_keeps_its_own_attack_approach() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let us = PlayerId(0);
    let id = world.spawn_militia(us, at(100, 100)).unwrap();
    let target = world.spawn_militia(PlayerId(1), at(108, 100)).unwrap();
    world.enlist(id, 1).unwrap();
    let unit = world.unit(id).unwrap();
    let goal = world.attack_goal(target, us).unwrap();
    let (min, range) = world.native_attack_ranges(us, &world.unit_state_stats(&unit));
    look(&mut world, false);
    assert!(world.field_rendezvous(&unit, &goal, min, range).is_some());
    world.set_human_seats(&[us]);
    assert!(world.holdable(id));
    assert!(world.field_rendezvous(&unit, &goal, min, range).is_none());
}

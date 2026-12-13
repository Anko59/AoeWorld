//! Marching fighters with nobody round their chunk sleep while they march,
//! and wake as soon as their proof may have ended.
use super::*;
use crate::DiplomaticStance;

fn marcher(w: &mut GameWorld) -> EntityId {
    let id = w.spawn_militia(PlayerId(0), at(40, 40)).unwrap();
    w.issue_move(id, at(60, 40)).unwrap();
    id
}

/// Whether the marcher falls asleep while still marching.
fn sleeps_marching(w: &mut GameWorld, id: EntityId) -> bool {
    (0..40).any(|_| {
        w.advance();
        w.combat.quiet.resting(id) && w.unit(id).is_some_and(|u| u.moving || u.planning)
    })
}

#[test]
fn a_marcher_with_nobody_near_sleeps_and_an_arrival_wakes_it() {
    let mut w = world();
    let id = marcher(&mut w);
    assert!(sleeps_marching(&mut w, id));
    w.spawn_villager(PlayerId(1), at(70, 40)).unwrap();
    assert!(!w.combat.quiet.resting(id));
}

#[test]
fn a_declaration_of_war_wakes_a_marcher_asleep_beside_an_ally() {
    let mut w = world();
    // Seats need a building; these stand far from the march.
    for (player, x) in [(PlayerId(0), 200), (PlayerId(1), 220)] {
        w.insert_building(
            player,
            crate::BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(x, 200, 4, 4),
            true,
        )
        .unwrap();
    }
    w.spawn_villager(PlayerId(1), at(70, 40)).unwrap();
    let id = marcher(&mut w);
    w.set_diplomatic_stance(PlayerId(0), PlayerId(1), DiplomaticStance::Ally)
        .unwrap();
    assert!(sleeps_marching(&mut w, id));
    w.set_diplomatic_stance(PlayerId(0), PlayerId(1), DiplomaticStance::Enemy)
        .unwrap();
    assert!(!w.combat.quiet.resting(id));
    for _ in 0..40 {
        w.advance();
    }
}

#[test]
fn a_sleeping_marcher_crossing_into_a_quiet_chunk_stays_asleep() {
    let mut w = world();
    let id = w.spawn_militia(PlayerId(0), at(60, 40)).unwrap();
    w.issue_move(id, at(120, 40)).unwrap();
    assert!(sleeps_marching(&mut w, id));
    let start = aoe_core::ChunkCoord::from_position(w.unit(id).unwrap().position);
    let mut crossed = false;
    for _ in 0..600 {
        w.advance();
        let here = aoe_core::ChunkCoord::from_position(w.unit(id).unwrap().position);
        crossed |= here != start;
        if crossed {
            break;
        }
    }
    assert!(crossed && w.combat.quiet.resting(id));
    assert!(w.combat_stats().roaming_rehomed > 0);
}

#[test]
fn a_sleeping_marcher_crossing_toward_an_enemy_wakes() {
    let mut w = world();
    let id = w.spawn_militia(PlayerId(0), at(60, 40)).unwrap();
    w.issue_move(id, at(120, 40)).unwrap();
    assert!(sleeps_marching(&mut w, id));
    w.spawn_villager(PlayerId(1), at(100, 40)).unwrap();
    let start = aoe_core::ChunkCoord::from_position(w.unit(id).unwrap().position);
    while aoe_core::ChunkCoord::from_position(w.unit(id).unwrap().position) == start {
        w.advance();
    }
    assert!(!w.combat.quiet.resting(id) && w.combat_stats().roaming_rehomed == 0);
}

#[test]
fn an_ally_arriving_near_a_sleeping_marcher_does_not_wake_it() {
    let mut w = world();
    for (player, x) in [(PlayerId(0), 200), (PlayerId(1), 220)] {
        w.insert_building(
            player,
            crate::BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(x, 200, 4, 4),
            true,
        )
        .unwrap();
    }
    let id = marcher(&mut w);
    w.set_diplomatic_stance(PlayerId(0), PlayerId(1), DiplomaticStance::Ally)
        .unwrap();
    assert!(sleeps_marching(&mut w, id));
    w.spawn_villager(PlayerId(1), at(70, 40)).unwrap();
    assert!(w.combat.quiet.resting(id));
}

#[test]
fn same_sight_preserves_a_roaming_proof_and_lost_or_changed_sight_wakes_once() {
    for changed in [false, true] {
        let mut w = world();
        let id = marcher(&mut w);
        assert!(sleeps_marching(&mut w, id));
        let los = w.unit_observer(&w.unit(id).unwrap()).unwrap().2;
        let quiet = &mut w.combat.quiet;
        quiet.take_rehomed();
        quiet.sighted(id, Some(los));
        assert!(quiet.resting(id));
        let next = changed.then_some(los + 1);
        quiet.sighted(id, next);
        assert!(!quiet.resting(id));
        quiet.sighted(id, next);
        assert_eq!(quiet.take_rehomed().1[1], 1);
        // The next acquisition pass checks the rotation and resting sets.
        w.advance();
    }
}

//! Firing positions must be reachable by the attacker, not by its target.
use super::*;
use crate::UnitKind;

fn coastal_world(island: bool) -> GameWorld {
    water_world(|x, y| x > 102 && !(island && (x, y) == (105, 100)))
}

fn island(kind: UnitKind) -> (GameWorld, EntityId, EntityId) {
    let mut w = coastal_world(true);
    let attacker = w.spawn_kind(PlayerId(0), kind, at(100, 100)).unwrap();
    let target = w.spawn_villager(PlayerId(1), at(105, 100)).unwrap();
    // A real land tile surrounded by eight water tiles.
    for y in 99..=101 {
        for x in 104..=106 {
            if (x, y) != (105, 100) {
                assert!(!w.tile_passable(TileCoord::new(x, y)));
            }
        }
    }
    (w, attacker, target)
}

#[test]
fn skirmisher_fires_at_an_isolated_target_without_pathing_onto_the_island() {
    let (mut w, skirm, target) = island(UnitKind::Skirmisher);
    w.issue_attack(PlayerId(0), skirm, target).unwrap();
    assert_eq!(w.movement_order(skirm).unwrap().destination, at(101, 100));
    ticks_until(&mut w, 100, |w| w.unit(target).unwrap().hp < 25);
    assert_eq!(w.unit(skirm).unwrap().attack_target, Some(target));
}

// Prefetched position searches never depend on the worker count.

/// Asked again, a foe behind a wall costs one question for each closed part of
/// the ground round it, and a hole in the wall is seen at once.
#[test]
fn a_foe_behind_a_wall_stays_refused_until_the_wall_has_a_hole() {
    let mut w = coastal_world(false);
    w.set_fog_disabled(true);
    let foe = PlayerId(1);
    let target = w.spawn_militia(foe, at(80, 80)).unwrap();
    let archer = |w: &mut GameWorld, x| {
        w.spawn_kind(PlayerId(0), UnitKind::Archer, at(x, 95))
            .unwrap()
    };
    let (first, second) = (archer(&mut w, 80), archer(&mut w, 84));
    assert!(w.attack_spot_free(first, target));
    let mut wall = Vec::new();
    for y in 70..=90 {
        for x in 70..=90 {
            if [70, 90].contains(&x) || [70, 90].contains(&y) {
                let tile = TileRect::from_xywh(x, y, 1, 1);
                wall.push(
                    w.insert_building(foe, crate::BuildingKind::StoneWall, tile, true)
                        .unwrap(),
                );
            }
        }
    }
    assert_eq!(w.combat.refused.kept(), 0);
    assert!(!w.attack_spot_free(first, target));
    assert_eq!(w.combat.refused.kept(), 1);
    assert!(!w.attack_spot_free(first, target));
    assert!(!w.attack_spot_free(second, target), "shared by comrades");
    let inside = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(88, 80))
        .unwrap();
    assert!(w.attack_spot_free(inside, target), "not cut off");
    assert_eq!(w.combat.refused.kept(), 1);
    w.remove_building(wall[0]);
    w.remove_building(wall[5]);
    assert!(w.attack_spot_free(first, target));
}

/// The target can die late in a tick, after its attacker had his turn. A save
/// made then still names it, and the loaded game has no attack left to end.
#[test]
fn a_save_made_as_the_target_dies_still_starts_the_queued_move() {
    let mut w = world();
    let id = w.spawn_militia(PlayerId(0), at(70, 100)).unwrap();
    let target = w.spawn_villager(PlayerId(1), at(90, 100)).unwrap();
    w.issue_player_attack(PlayerId(0), &[id], target).unwrap();
    w.issue_queued_move(id, at(70, 90)).unwrap();
    advance(&mut w, 5);
    w.issue_delete(PlayerId(1), &[target]).unwrap();
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for w in [&mut w, &mut restored] {
        advance(w, 600);
        assert_eq!(w.unit(id).unwrap().position, at(70, 90));
    }
}

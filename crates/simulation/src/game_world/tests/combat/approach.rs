//! Firing positions must be reachable by the attacker, not by its target.
use super::*;
use crate::UnitKind;
use aoe_map::{FieldPyramid, MapPackage, PyramidLevel, WaterPage, ordered_water_page_root};

fn coast() -> (GameWorld, i32) {
    (water_world(false), 102)
}

fn water_world(island: bool) -> GameWorld {
    let (mut package, pages, _) = super::super::economy::fixture::flat_fixture(true);
    package.request.requested_side_meters = 15_360;
    let mut water = Vec::new();
    let mut levels = Vec::new();
    for level in 0..=8 {
        let axis = 256_u16 >> level;
        let mut level_pages = Vec::new();
        for py in 0..axis.div_ceil(64) {
            for px in 0..axis.div_ceil(64) {
                let side = axis.min(64) as u8;
                let ocean = (0..u16::from(side) * u16::from(side))
                    .map(|i| {
                        let x = (px * 64 + i % u16::from(side)) << level;
                        let y = (py * 64 + i / u16::from(side)) << level;
                        if x <= 102 || (island && (x, y) == (105, 100)) {
                            0
                        } else {
                            100
                        }
                    })
                    .collect();
                level_pages.push(WaterPage {
                    level,
                    x: px,
                    y: py,
                    width: side,
                    height: side,
                    ocean_coverage_percent: ocean,
                    inland_coverage_percent: vec![0; usize::from(side).pow(2)],
                });
            }
        }
        levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: ordered_water_page_root(&level_pages).unwrap(),
        });
        water.extend(level_pages);
    }
    package.environment.water = Some(FieldPyramid { levels });
    let package = MapPackage::with_prepared_environment(
        1,
        package.request,
        Vec::new(),
        package.projection,
        package.provenance,
        package.environment,
    )
    .unwrap();
    GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap()
}

fn island(kind: UnitKind) -> (GameWorld, EntityId, EntityId) {
    let mut w = water_world(true);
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

#[test]
fn attack_without_a_reachable_firing_position_is_rejected_clearly() {
    let (mut w, militia, target) = island(UnitKind::Militia);
    let error = w.issue_attack(PlayerId(0), militia, target).unwrap_err();
    assert!(
        error.to_string().contains("reachable attack position"),
        "{error}"
    );
    assert_eq!(w.unit(militia).unwrap().attack_target, None);
    assert!(w.movement_order(militia).is_none());
}

#[test]
fn shore_attack_replay_preserves_the_canonical_hash() {
    let run = || {
        let (mut w, shore) = coast();
        let archer = w
            .spawn_kind(PlayerId(0), UnitKind::Archer, at(shore - 2, 100))
            .unwrap();
        let ship = w
            .spawn_kind(PlayerId(1), UnitKind::FishingShip, at(shore + 3, 100))
            .unwrap();
        w.issue_attack(PlayerId(0), archer, ship).unwrap();
        advance(&mut w, 100);
        w.canonical_hash()
    };
    assert_eq!(run(), run());
}

#[test]
fn an_unchanged_firing_destination_keeps_the_one_second_repath_cadence() {
    let mut w = world();
    let attacker = w.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let target = w.spawn_villager(PlayerId(1), at(110, 100)).unwrap();
    w.issue_attack(PlayerId(0), attacker, target).unwrap();
    let destination = w.movement_order(attacker).unwrap().destination;
    let first_due = w.combat.attackers[&attacker].repath_tick;
    advance(&mut w, 20);
    assert_eq!(w.movement_order(attacker).unwrap().destination, destination);
    assert_eq!(w.combat.attackers[&attacker].repath_tick, first_due + 20);
}

// Prefetched position searches never depend on the worker count.

#[test]
fn a_hunter_whose_kill_lies_on_an_island_it_cannot_walk_to_gives_it_up() {
    let mut w = water_world(true);
    w.set_fog_disabled(true);
    let hunter = w.spawn_villager(PlayerId(0), at(101, 100)).unwrap();
    let deer = w
        .spawn_animal(crate::AnimalKind::Deer, at(105, 100))
        .unwrap();
    w.advance();
    w.issue_hunt(PlayerId(0), &[hunter], deer).unwrap();
    for _ in 0..400 {
        w.advance();
    }
    assert!(
        w.animal(deer).is_some_and(|a| a.hp == 0),
        "the deer was shot"
    );
    // Waiting at a carcass it can never reach would keep it busy for good.
    assert_eq!(w.hunting_target(hunter), None);
    assert_eq!(w.unit(hunter).unwrap().task, UnitTask::Idle);
}

/// Asked again, a foe behind a wall costs one question for each closed part of
/// the ground round it, and a hole in the wall is seen at once.
#[test]
fn a_foe_behind_a_wall_stays_refused_until_the_wall_has_a_hole() {
    let mut w = water_world(false);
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

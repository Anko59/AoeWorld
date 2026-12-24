//! Walls lay the pieces that fit; gates and stone go over own walls (#2528).
use super::*;
use aoe_core::TileRect;

const ME: PlayerId = PlayerId(0);

fn castle_village() -> (GameWorld, EntityId) {
    let (mut world, _, _) = village();
    world.set_fog_disabled(true);
    set_stock(&mut world, 1_000, 1_000, 0, 1_000);
    world.economy.players.get_mut(&ME).unwrap().age = crate::Age::Castle;
    let worker = villager_at(&mut world, 99, 100);
    (world, worker)
}

/// A finished wall of `kind` down x = 102, y 96 to 105.
fn standing(world: &mut GameWorld, kind: BuildingKind) -> Vec<EntityId> {
    (96..=105)
        .map(|y| {
            let rect = TileRect::from_xywh(102, y, 1, 1);
            world.insert_building(ME, kind, rect, true).unwrap()
        })
        .collect()
}

fn closed(world: &GameWorld) -> bool {
    (96..=105).all(|y| !world.tile_passable(at(102, y)))
}

#[test]
fn a_dragged_wall_lays_what_fits_and_charges_only_that() {
    let (mut world, worker) = castle_village();
    let house = TileRect::from_xywh(104, 100, 2, 2);
    world
        .insert_building(ME, BuildingKind::House, house, true)
        .unwrap();
    let wood = stock(&world).1;
    let ids = world
        .issue_build_wall(
            ME,
            &[worker],
            BuildingKind::PalisadeWall,
            at(101, 100),
            at(109, 100),
            false,
        )
        .unwrap();
    let laid: Vec<_> = ids
        .iter()
        .map(|id| world.building(*id).unwrap().footprint.min.x)
        .collect();
    assert_eq!(laid, [101, 102, 103, 106, 107, 108, 109]);
    assert_eq!(stock(&world).1, wood - 2 * 7);
    assert_eq!(world.counters()["wall_tiles_skipped"], 2);
    assert_eq!(world.economy.builders[&worker].building, ids[0]);
    for id in ids {
        finish(&mut world, id, 4_000);
    }
}

#[test]
fn a_line_that_outgrows_the_stock_is_refused_and_changes_nothing() {
    let (mut world, worker) = castle_village();
    set_stock(&mut world, 0, 6, 0, 0);
    let before = world.canonical_hash();
    let mut order = |last: i32| {
        let (from, to) = (at(101, 100), at(last, 100));
        world.issue_build_wall(ME, &[worker], BuildingKind::PalisadeWall, from, to, false)
    };
    assert_eq!(order(104), Err(EconomyError::InsufficientResources));
    assert_eq!(world.canonical_hash(), before);
}

#[test]
fn ground_beyond_a_cliff_is_not_taken_for_cut_off() {
    use crate::game_world::economy::wall::all_cut;
    let cut = [at(5, 5), at(6, 5)].into_iter().collect();
    let beside = [at(6, 5), at(7, 5)];
    assert!(all_cut(&beside, &cut, |_, _| true));
    assert!(!all_cut(&beside, &cut, |from, to| from.x < 7 && to.x < 7));
    assert!(!all_cut(&[at(8, 5)], &cut, |_, _| true));
}

#[test]
fn a_line_with_no_room_at_all_is_refused_and_changes_nothing() {
    let (mut world, worker) = castle_village();
    standing(&mut world, BuildingKind::StoneWall);
    let before = world.canonical_hash();
    for kind in [BuildingKind::StoneWall, BuildingKind::PalisadeWall] {
        assert_eq!(
            world.issue_build_wall(ME, &[worker], kind, at(102, 97), at(102, 104), false),
            Err(EconomyError::InvalidFootprint)
        );
    }
    assert_eq!(world.canonical_hash(), before);
}

#[test]
fn a_gate_on_a_standing_wall_turns_with_it_and_never_opens_the_line() {
    for (wall, gate) in [
        (BuildingKind::PalisadeWall, BuildingKind::PalisadeGate),
        (BuildingKind::StoneWall, BuildingKind::StoneGate),
        (BuildingKind::PalisadeWall, BuildingKind::StoneGate),
    ] {
        let (mut world, worker) = castle_village();
        let walls = standing(&mut world, wall);
        let id = world
            .issue_build(ME, &[worker], gate, at(102, 99), false)
            .unwrap();
        let rect = world.building(id).unwrap().footprint;
        assert_eq!(rect, TileRect::from_xywh(102, 99, 1, 4));
        assert!(walls.iter().all(|id| world.building(*id).is_some()));
        for _ in 0..12_000 {
            assert!(closed(&world), "the line stays shut while the gate goes up");
            world.advance();
            if world.building(id).unwrap().is_complete() {
                break;
            }
        }
        assert!(world.building(id).unwrap().is_complete());
        let left = walls.iter().filter(|id| world.building(**id).is_some());
        assert_eq!(left.count(), 6, "the four pieces under the gate are gone");
    }
}

#[test]
fn a_gate_replaces_wall_foundations_and_refunds_them() {
    let (mut world, worker) = castle_village();
    let stone = stock(&world).3;
    let wall = BuildingKind::StoneWall;
    let ids = world
        .issue_build_wall(ME, &[worker], wall, at(102, 96), at(102, 105), false)
        .unwrap();
    let gate = world
        .issue_build(ME, &[worker], BuildingKind::StoneGate, at(102, 98), false)
        .unwrap();
    let left = ids.iter().filter(|id| world.building(**id).is_some());
    assert_eq!(left.count(), 6);
    let paid =
        BuildingKind::StoneWall.rules().cost.stone * 6 + BuildingKind::StoneGate.rules().cost.stone;
    assert_eq!(stock(&world).3, stone - paid);
    finish(&mut world, gate, 12_000);
}

#[test]
fn a_gate_cancelled_before_work_leaves_the_wall_standing() {
    let (mut world, worker) = castle_village();
    let walls = standing(&mut world, BuildingKind::StoneWall);
    let before = stock(&world);
    let gate = world
        .issue_build(ME, &[worker], BuildingKind::StoneGate, at(102, 99), false)
        .unwrap();
    assert!(
        world
            .issue_build(ME, &[worker], BuildingKind::StoneGate, at(102, 100), false)
            .is_err(),
        "one gate at a time on the same pieces"
    );
    world.issue_cancel_construction(ME, gate).unwrap();
    assert_eq!(stock(&world), before);
    assert!(closed(&world));
    assert!(walls.iter().all(|id| world.building(*id).is_some()));
}

#[test]
fn a_planned_gate_on_a_wall_survives_a_save() {
    let (mut world, worker) = castle_village();
    standing(&mut world, BuildingKind::StoneWall);
    let gate = world
        .issue_build(ME, &[worker], BuildingKind::StoneGate, at(102, 99), false)
        .unwrap();
    let (mut restored, report) =
        super::super::super::snapshot_roundtrip::roundtrip(&world, super::super::super::world());
    assert_eq!(report.buildings_lost, 0, "{report:?}");
    assert!(closed(&restored));
    finish(&mut restored, gate, 12_000);
    assert_eq!(restored.buildings().filter(|b| b.kind.is_wall()).count(), 6);
}

#[test]
fn stone_goes_over_palisade_and_leaves_gates_alone() {
    let (mut world, worker) = castle_village();
    standing(&mut world, BuildingKind::PalisadeWall);
    let gate = world
        .issue_build(
            ME,
            &[worker],
            BuildingKind::PalisadeGate,
            at(102, 99),
            false,
        )
        .unwrap();
    finish(&mut world, gate, 12_000);
    let ids = world
        .issue_build_wall(
            ME,
            &[worker],
            BuildingKind::StoneWall,
            at(102, 96),
            at(102, 105),
            false,
        )
        .unwrap();
    assert_eq!(ids.len(), 6);
    for id in ids {
        finish(&mut world, id, 12_000);
    }
    let kinds = |kind| world.buildings().filter(|b| b.kind == kind).count();
    assert_eq!(kinds(BuildingKind::StoneWall), 6);
    assert_eq!(kinds(BuildingKind::PalisadeWall), 0);
    assert_eq!(kinds(BuildingKind::PalisadeGate), 1);
}

#[test]
fn a_foreign_wall_is_never_replaced() {
    let (mut world, worker) = castle_village();
    let rect = TileRect::from_xywh(103, 100, 1, 1);
    let theirs = world
        .insert_building(PlayerId(1), BuildingKind::PalisadeWall, rect, true)
        .unwrap();
    let ids = world
        .issue_build_wall(
            ME,
            &[worker],
            BuildingKind::StoneWall,
            at(102, 100),
            at(104, 100),
            false,
        )
        .unwrap();
    assert_eq!(ids.len(), 2);
    assert!(
        world
            .issue_build(ME, &[worker], BuildingKind::StoneGate, at(103, 100), false)
            .is_err()
    );
    assert!(world.building(theirs).is_some());
}

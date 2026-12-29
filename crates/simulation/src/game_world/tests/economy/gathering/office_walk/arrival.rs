use super::*;

#[test]
fn unwatched_gold_and_farm_work_start_at_the_site_after_travel() {
    let mut w = crate::game_world::tests::far_orders::wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let mine = ResourceNode::starting(TileCoord::new(220, 200), ResourceKind::Gold).unwrap();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        overlay.insert_starting_resource(generator, mine).unwrap();
    }
    let field = aoe_core::TileRect::from_xywh(218, 206, 5, 5);
    let farm = w
        .insert_building(player, crate::BuildingKind::Farm, field, true)
        .unwrap();
    w.prepare_navigation(&|| false).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, FAR);
    let mut spawn = |y| {
        w.spawn_villager(
            player,
            WorldPosition::from_tile_center(TileCoord::new(205, y)).unwrap(),
        )
        .unwrap()
    };
    let miner = spawn(200);
    let farmer = spawn(206);
    w.issue_gather(player, miner, mine.id).unwrap();
    w.issue_farm(player, farmer, farm).unwrap();
    let start = positions(&w, &[miner, farmer]);
    advance(&mut w, 40);
    assert_eq!(positions(&w, &[miner, farmer]), start);
    for id in [miner, farmer] {
        assert_eq!(w.unit(id).unwrap().task, UnitTask::Moving);
    }
    let mut seen = [false; 2];
    for _ in 0..1_200 {
        w.advance();
        if w.unit(miner).unwrap().task == UnitTask::Gathering {
            assert!(w.at_work_position(miner, mine.tile));
            seen[0] = true;
        }
        let unit = w.unit(farmer).unwrap();
        if unit.task == UnitTask::Farming {
            assert!(field.contains(unit.position.tile_floor()));
            seen[1] = true;
        }
    }
    assert_eq!(seen, [true; 2]);
    let arrived = w.unit(miner).unwrap();
    let mut facing = arrived;
    facing.face_tile(mine.tile);
    assert_eq!(arrived.facing, facing.facing, "faces its mine");
    // Another worker may still take the place the parked miner shares.
    let other = w.spawn_villager(player, arrived.position).unwrap();
    assert!(w.destination_point_reserved(arrived.position, other));
    assert_eq!(
        w.resource_work_spot(other, mine.tile),
        Some(arrived.position)
    );
}

#[test]
fn saving_on_the_way_does_not_restart_the_walk_to_work() {
    use crate::game_world::tests::{far_orders::wide_world, snapshot_roundtrip::roundtrip};

    let (mut original, ids) = camp_world(16, false);
    advance(&mut original, 80);
    let id = ids[0];
    assert_eq!(original.unit(id).unwrap().task, UnitTask::Moving);
    let mut fresh = wide_world();
    fresh.set_unwatched_trips(true);
    fresh.set_human_seats(&[PlayerId(1)]);
    look(&mut fresh, FAR);
    let (mut restored, report) = roundtrip(&original, fresh);
    assert_eq!(report.units_lost, 0);
    for _ in 0..1_000 {
        original.advance();
        restored.advance();
        let task = original.unit(id).unwrap().task;
        assert_eq!(
            restored.unit(id).unwrap().task,
            task,
            "tick {:?}",
            original.tick
        );
        if task == UnitTask::Gathering {
            assert!(restored.at_work_position(id, restored.gather_tile(id).unwrap()));
            return;
        }
    }
    panic!("worker never reached the tree");
}

use super::*;

#[test]
fn queued_group_farms_leave_one_farmer_on_each_completed_farm() {
    fn run() -> [u8; 32] {
        let (mut world, first, _, farm) = mill_and_farm();
        let workers = [
            first,
            villager_at(&mut world, 106, 104),
            villager_at(&mut world, 107, 104),
        ];
        world.issue_construct(PlayerId(0), &workers, farm).unwrap();
        let mut farms = vec![farm];
        // The first farm spans x 103..=106, so the next two start at 107 and 111.
        for x in [107, 111] {
            fixture::survey(&mut world, PlayerId(0), at(x + 1, 101), 3);
            farms.push(
                world
                    .issue_build(PlayerId(0), &workers, BuildingKind::Farm, at(x, 100), true)
                    .unwrap(),
            );
        }
        // Three 4x4 fields in a row: the farmers walk further around them.
        advance(&mut world, 6000);
        for farm in farms {
            let footprint = world.building(farm).unwrap().footprint;
            let centre = TileCoord::new(
                footprint.min.x + footprint.width() / 2,
                footprint.min.y + footprint.height() / 2,
            );
            assert_eq!(
                workers
                    .iter()
                    .filter(|id| world
                        .unit(**id)
                        .is_some_and(|u| u.task == UnitTask::Farming)
                        && world.gather_tile(**id) == Some(centre))
                    .count(),
                1,
                "farm {farm:?} must have one farmer"
            );
        }
        assert_eq!(
            workers
                .iter()
                .filter(|id| world.gathering_kind(**id) == Some(ResourceKind::Food))
                .count(),
            workers.len()
        );
        world.canonical_hash()
    }
    assert_eq!(run(), run(), "farm assignment replays deterministically");
}

#[test]
fn queued_mixed_farmer_and_idle_orders_include_every_selected_worker() {
    fn run(kind: BuildingKind) -> [u8; 32] {
        let (mut world, farmer, _, farm) = mill_and_farm();
        finish(&mut world, farm, 700);
        advance(&mut world, 100);
        assert_eq!(world.unit(farmer).unwrap().task, UnitTask::Farming);
        let idle = villager_at(&mut world, 107, 104);
        assert_eq!(world.unit(idle).unwrap().task, UnitTask::Idle);
        fixture::survey(&mut world, PlayerId(0), at(110, 101), 4);
        let target = world
            .issue_build(PlayerId(0), &[farmer, idle], kind, at(109, 100), true)
            .unwrap();
        for worker in [farmer, idle] {
            assert_eq!(
                world.economy.builders.get(&worker).map(|job| job.building),
                Some(target),
                "every selected worker must receive the queued {kind:?} order"
            );
        }
        assert_eq!(world.gathering_kind(farmer), None);
        finish(&mut world, target, 1400);
        world.canonical_hash()
    }
    for kind in [BuildingKind::House, BuildingKind::Farm] {
        assert_eq!(run(kind), run(kind));
    }
}

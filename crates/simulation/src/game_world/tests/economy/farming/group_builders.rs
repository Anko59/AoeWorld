use super::*;

#[test]
fn queued_group_farms_leave_one_farmer_on_each_completed_farm() {
    fn run() -> [u8; 32] {
        let (mut world, first, _, farm) = mill_and_farm();
        let workers = [
            first,
            villager_at(&mut world, 106, 105),
            villager_at(&mut world, 107, 105),
        ];
        world.issue_construct(PlayerId(0), &workers, farm).unwrap();
        let mut farms = vec![farm];
        // The first farm spans x 103..=107, so the next two start at 108 and 113.
        for x in [108, 113] {
            fixture::survey(&mut world, PlayerId(0), at(x + 2, 102), 3);
            farms.push(
                world
                    .issue_build(PlayerId(0), &workers, BuildingKind::Farm, at(x, 100), true)
                    .unwrap(),
            );
        }
        // Three 5x5 fields in a row: the farmers walk further around them.
        advance(&mut world, 6000);
        for farm in farms {
            let footprint = world.building(farm).unwrap().footprint;
            let centre = TileCoord::new(
                footprint.min.x + footprint.width() / 2,
                footprint.min.y + footprint.height() / 2,
            );
            // On its field or on the way to the Mill with a load: the third
            // field lies 13 tiles from it, so its farmer is often on the road.
            let farmers: Vec<_> = workers
                .iter()
                .filter(|id| world.gather_tile(**id) == Some(centre))
                .map(|id| world.unit(*id).unwrap().task)
                .collect();
            assert!(
                matches!(farmers[..], [UnitTask::Farming | UnitTask::Returning]),
                "farm {farm:?} must have one farmer at work, not {farmers:?}"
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

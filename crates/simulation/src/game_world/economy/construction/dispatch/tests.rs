use super::*;

#[test]
fn repairs_beyond_the_priority_slice_get_a_dispatch_turn() {
    let mut dispatch = ConstructionDispatch::default();
    let defence = EntityId(1);
    let second_defence = EntityId(2);
    let house = EntityId(3);
    let foundation = EntityId(4);
    let ids = [defence, second_defence, house, foundation];
    dispatch.sites.extend(ids.map(|site| (site, None)));
    dispatch
        .repairs
        .queued
        .extend([(false, defence), (false, second_defence), (true, house)]);
    let mut seen = BTreeSet::new();
    for _ in 0..ids.len() {
        let (cursor, sites) = dispatch.sites_for_pass(1);
        assert!(
            sites
                .first()
                .is_some_and(|id| [defence, second_defence].contains(id))
        );
        dispatch.cursor = cursor;
        seen.extend(sites);
    }
    assert_eq!(seen, BTreeSet::from(ids));
}

/// A villager who steps off a site is found where it stands now, once.
#[test]
fn a_roster_follows_a_villager_that_moved() {
    let mut world =
        GameWorld::new(aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(0)).unwrap()).unwrap();
    let at = |x, y| aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let player = PlayerId(0);
    let worker = world.spawn_villager(player, at(15, 20)).unwrap();
    let vacancy = |x| Vacancy {
        footprint: TileRect::from_xywh(x, 20, 2, 2),
        target: TileRect::from_xywh(x, 20, 2, 2),
        reach: 3,
        works: false,
        jobless_only: false,
    };
    let mut rosters = BTreeMap::from([(player, world.hiring_roster(player))]);
    let found = |world: &GameWorld, rosters: &BTreeMap<PlayerId, Roster>, x| {
        world
            .candidates_for(&rosters[&player], &vacancy(x))
            .into_iter()
            .map(|(_, _, id)| id)
            .collect::<Vec<_>>()
    };
    assert_eq!(found(&world, &rosters, 12), [worker]);

    let index = world.lookup[&worker];
    world.units[index].state.previous_position = at(15, 20);
    world.units[index].state.position = at(20, 20);
    world.moved_applicants(&mut rosters, &[worker]);
    assert_eq!(found(&world, &rosters, 21), [worker]);
    assert!(found(&world, &rosters, 10).is_empty());
}

use super::*;

const OWNER: PlayerId = PlayerId(0);

fn at(x: i32, y: i32) -> aoe_core::WorldPosition {
    aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn open_world() -> GameWorld {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(0)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    world
}

fn house(world: &mut GameWorld, player: PlayerId, x: i32, y: i32) -> EntityId {
    let footprint = TileRect::from_xywh(x, y, 2, 2);
    world
        .insert_building(player, BuildingKind::House, footprint, false)
        .unwrap()
}

/// Whom the site finds in its realm's roster, which must be whom it would find
/// in a roster of the whole realm.
fn hired(
    world: &GameWorld,
    rosters: &BTreeMap<PlayerId, Roster>,
    site: EntityId,
    jobless_only: bool,
) -> Vec<EntityId> {
    let footprint = world.building(site).unwrap().footprint;
    let works = world.economy.dispatch.is_works(site);
    let vacancy = Vacancy {
        footprint,
        target: footprint,
        reach: if works { WORKS_REACH } else { AUTOMATIC_REACH },
        works,
        jobless_only,
    };
    let found = world.candidates_for(&rosters[&OWNER], &vacancy);
    world.assert_candidates(&rosters[&OWNER], &vacancy, &found);
    let mut ids: Vec<_> = found.into_iter().map(|(_, _, id)| id).collect();
    ids.sort_unstable();
    ids
}

/// Who steps off another foundation into a site's reach was not on the roster.
#[test]
fn a_villager_that_steps_into_reach_joins_the_roster() {
    let mut world = open_world();
    let worker = world.spawn_villager(OWNER, at(70, 100)).unwrap();
    let site = house(&mut world, OWNER, 100, 100);
    let mut rosters = world.hiring_rosters(&[site]);
    assert!(rosters[&OWNER].ids().is_empty());

    let index = world.lookup[&worker];
    for (from, to, expected) in [(70, 95, vec![worker]), (95, 70, vec![])] {
        world.units[index].state.previous_position = at(from, 100);
        world.units[index].state.position = at(to, 100);
        world.moved_applicants(&mut rosters, &[worker]);
        assert_eq!(hired(&world, &rosters, site, false), expected);
    }
}

#[test]
fn realms_hire_the_same_crews_on_one_and_four_workers() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = open_world();
                let mut sites = Vec::new();
                for n in 0..6 {
                    let (player, x) = (PlayerId(n), 30 + 30 * i32::from(n));
                    for y in 58..62 {
                        world.spawn_villager(player, at(x - 4, y)).unwrap();
                        world.spawn_villager(player, at(x, y + 100)).unwrap();
                    }
                    sites.push(house(&mut world, player, x, 60));
                }
                world.queue_foundations(&sites, None);
                for _ in 0..60 {
                    world.advance();
                }
                for &site in &sites {
                    assert!(world.economy.builders.assigned_count(site) > 0);
                }
                world.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}

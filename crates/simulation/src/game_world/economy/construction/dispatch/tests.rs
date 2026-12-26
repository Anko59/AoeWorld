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
        target: if works {
            TileRect::from_xywh(footprint.min.x, footprint.min.y, 1, 1)
        } else {
            footprint
        },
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

/// A Vassal's works leave out whom a Steward keeps busy, the other sites whom
/// they cannot reach, and nobody a site could hire is missing.
#[test]
fn a_roster_names_whom_the_sites_of_its_pass_could_take() {
    let mut world = open_world();
    let town = TileRect::from_xywh(60, 60, 4, 4);
    let town = world
        .insert_building(OWNER, BuildingKind::TownCenter, town, true)
        .unwrap();
    let steward = world
        .spawn_kind(OWNER, UnitKind::Steward, at(59, 61))
        .unwrap();
    world.issue_garrison(OWNER, steward, town).unwrap();
    for _ in 0..40 {
        world.advance();
    }
    // `stray` stands in the domain unclaimed, `far` outside it.
    let [busy, jobless, stray, far] =
        [80, 81, 82, 190].map(|x| world.spawn_villager(OWNER, at(x, 60)).unwrap());
    for worker in [busy, jobless] {
        world.claim_steward_worker(steward, worker, aoe_map::ResourceKind::Food);
        assert_eq!(world.steward_controller(worker), Some(steward));
    }
    world.steward_note_search_in_vain(steward, jobless);
    let near = house(&mut world, OWNER, 84, 60);
    let away = house(&mut world, OWNER, 110, 60);
    world.economy.dispatch.sites.insert(near, None);

    let holder = Some(EntityId(9_999));
    world.economy.dispatch.sites.insert(away, holder);
    let works = world.hiring_rosters(&[away]);
    assert_eq!(works[&OWNER].ids(), [jobless, stray, far]);
    assert_eq!(hired(&world, &works, away, false), [jobless, far]);
    assert_eq!(hired(&world, &works, away, true), [jobless]);

    let plain = world.hiring_rosters(&[near]);
    assert_eq!(plain[&OWNER].ids(), [busy, jobless, stray]);
    assert_eq!(hired(&world, &plain, near, false), [busy, jobless, stray]);
    assert_eq!(hired(&world, &plain, near, true), [jobless]);

    let both = world.hiring_rosters(&[near, away]);
    assert_eq!(both[&OWNER].ids(), [busy, jobless, stray, far]);
    assert_eq!(hired(&world, &both, near, false), [busy, jobless, stray]);
    assert_eq!(hired(&world, &both, away, false), [jobless, far]);

    world.economy.dispatch.sites.insert(away, None);
    let nobody = world.hiring_rosters(&[away]);
    assert!(nobody[&OWNER].ids().is_empty());
    assert!(hired(&world, &nobody, away, false).is_empty());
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

#[test]
fn overlapping_works_read_their_neighbourhood_once_even_in_a_large_realm() {
    let config = aoe_core::WorldConfig::new(1024, 1024, aoe_core::Seed(0)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    let [near, edge, far] =
        [255, 384, 800].map(|x| world.spawn_villager(OWNER, at(x, 256)).unwrap());
    world.spawn_villager(PlayerId(1), at(254, 256)).unwrap();
    let plain = house(&mut world, OWNER, 252, 256);
    let works = house(&mut world, OWNER, 256, 256);
    world.economy.dispatch.sites.insert(plain, None);
    world
        .economy
        .dispatch
        .sites
        .insert(works, Some(EntityId(9_999)));
    let both = world.hiring_rosters(&[plain, works]);
    assert_eq!(world.hiring_roster(OWNER).ids(), [near, edge, far]);
    assert_eq!(both[&OWNER].ids(), [near, edge]);
    assert_eq!(hired(&world, &both, plain, false), [near]);
    assert_eq!(hired(&world, &both, works, false), [near, edge]);
}

#[test]
fn two_late_vacancies_each_read_their_own_neighbourhood() {
    let dispatch = |prepared| {
        let mut world = open_world();
        let sites = [32, 192].map(|x| {
            world.spawn_villager(OWNER, at(x - 4, 60)).unwrap();
            house(&mut world, OWNER, x, 60)
        });
        let mut rosters = if prepared {
            world.hiring_rosters(&sites)
        } else {
            BTreeMap::new()
        };
        let mut changed = Vec::new();
        let hired =
            sites.map(|site| world.dispatch_foundation(site, 1, 1, &mut rosters, &mut changed));
        assert_eq!(world.route_metrics.crew_searches, 2);
        assert_eq!(rosters.contains_key(&OWNER), prepared);
        (hired, changed, world.canonical_hash())
    };
    assert_eq!(dispatch(false), dispatch(true));
}

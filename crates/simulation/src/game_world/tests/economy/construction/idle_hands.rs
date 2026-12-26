//! Idle villagers of a person and unfinished foundations nobody builds find
//! each other within a thirty-tile walk (#2363).
use super::super::{buildings::*, *};
use aoe_core::TileRect;

mod parked;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn seated() -> GameWorld {
    let (mut world, _, _) = village();
    world.set_human_seats(&[PlayerId(0)]);
    world
}

fn house(world: &mut GameWorld, x: i32) -> EntityId {
    let rect = TileRect::from_xywh(x, 100, 2, 2);
    world
        .insert_building(PlayerId(0), BuildingKind::House, rect, false)
        .unwrap()
}

fn job(world: &GameWorld, builder: EntityId) -> Option<EntityId> {
    world.economy.builders.get(&builder).map(|t| t.building)
}

/// As when his save opens: the site was placed long ago, the villager is idle.
#[test]
fn an_idle_villager_builds_a_lone_foundation_twenty_tiles_away_but_not_forty() {
    for (x, taken) in [(120, true), (140, false)] {
        let mut world = seated();
        let idle = villager_at(&mut world, 99, 100);
        let site = house(&mut world, x);
        advance(&mut world, 5);
        assert_eq!(job(&world, idle), taken.then_some(site), "site at {x}");
    }
}

/// The last builder is sent away: the site calls the idle villager near it,
/// and the one its owner moved stays where it was sent.
#[test]
fn a_site_whose_last_builder_is_sent_away_calls_the_idle_villager_near_it() {
    let mut world = seated();
    let builder = villager_at(&mut world, 118, 100);
    let site = house(&mut world, 120);
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    advance(&mut world, 5);
    let idle = villager_at(&mut world, 99, 100);
    advance(&mut world, 5);
    let away = WorldPosition::from_tile_center(at(112, 104)).unwrap();
    world.issue_move(builder, away).unwrap();
    advance(&mut world, 5);
    assert_eq!(job(&world, idle), Some(site));
    advance(&mut world, 400);
    assert_eq!(job(&world, builder), None);
}

#[test]
fn a_villager_its_owner_stopped_stays_beside_the_foundation() {
    let mut world = seated();
    let builder = villager_at(&mut world, 99, 100);
    let site = house(&mut world, 104);
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    advance(&mut world, 5);
    world.issue_stop(PlayerId(0), builder).unwrap();
    advance(&mut world, 100);
    assert_eq!(job(&world, builder), None);
}

/// Shift adds work to a builder, it does not post it: when others finished
/// the queued site first, a lone foundation still calls it.
#[test]
fn a_builder_whose_queued_site_others_finished_still_answers_a_lone_foundation() {
    let mut world = seated();
    let builder = villager_at(&mut world, 99, 100);
    let first = house(&mut world, 101);
    world
        .issue_construct(PlayerId(0), &[builder], first)
        .unwrap();
    set_stock(&mut world, 0, 1000, 0, 0);
    fixture::survey(&mut world, PlayerId(0), at(104, 100), 4);
    let queued = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(104, 100),
            true,
        )
        .unwrap();
    let helpers: Vec<_> = (99..103).map(|y| villager_at(&mut world, 107, y)).collect();
    world
        .issue_construct(PlayerId(0), &helpers, queued)
        .unwrap();
    let mut others_first = false;
    for _ in 0..4_000 {
        world.advance();
        if job(&world, builder).is_none() {
            break;
        }
        others_first |= world.building(queued).unwrap().is_complete();
    }
    assert!(
        others_first,
        "fixture: the helpers finish before the builder"
    );
    assert_eq!(job(&world, builder), None);
    world.issue_delete(PlayerId(0), &helpers).unwrap();
    let lone = house(&mut world, 112);
    let last = villager_at(&mut world, 116, 100);
    world.issue_construct(PlayerId(0), &[last], lone).unwrap();
    world.issue_delete(PlayerId(0), &[last]).unwrap();
    advance(&mut world, 5);
    assert_eq!(job(&world, builder), Some(lone));
}

#[test]
fn a_second_builder_joins_a_new_farm_when_nothing_else_is_near() {
    let mut world = seated();
    let rect = TileRect::from_xywh(106, 100, 3, 3);
    let farm = world
        .insert_building(PlayerId(0), BuildingKind::Farm, rect, false)
        .unwrap();
    let sower = villager_at(&mut world, 105, 100);
    world.issue_construct(PlayerId(0), &[sower], farm).unwrap();
    let idle = villager_at(&mut world, 99, 100);
    advance(&mut world, 5);
    assert_eq!(job(&world, idle), Some(farm));
}

/// A save does not say who ordered a job, so no builder comes back as sent.
#[test]
fn a_loaded_builder_does_not_count_as_sent_by_its_owner() {
    let mut world = seated();
    let builder = villager_at(&mut world, 99, 100);
    let site = house(&mut world, 104);
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    advance(&mut world, 5);
    assert!(world.sent_by_owner(builder));
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(job(&restored, builder), Some(site));
    assert!(!restored.sent_by_owner(builder));
}

/// Told to stop beside a foundation, it still stands there after a load. One
/// that was idle of itself goes and builds.
#[test]
fn a_stopped_villager_stays_stopped_after_a_load() {
    for stopped in [true, false] {
        let mut world = seated();
        let villager = villager_at(&mut world, 99, 100);
        if stopped {
            world.issue_stop(PlayerId(0), villager).unwrap();
        }
        let site = house(&mut world, 104);
        let snapshot = world.snapshot([0; 32]).unwrap();
        let mut restored = GameWorld::new(world.config()).unwrap();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        restored.set_human_seats(&[PlayerId(0)]);
        advance(&mut restored, 100);
        let expected = (!stopped).then_some(site);
        assert_eq!(job(&restored, villager), expected, "stopped: {stopped}");
    }
}

/// A walk an office gave is ordered again by the load. That is no order of
/// the owner, so the villager is not marked as put there.
#[test]
fn a_loaded_walk_does_not_count_as_the_owners_order() {
    let mut world = seated();
    let walker = villager_at(&mut world, 99, 100);
    world.economy.stewards.automatic = true;
    let there = WorldPosition::from_tile_center(at(112, 104)).unwrap();
    world.issue_move(walker, there).unwrap();
    world.economy.stewards.automatic = false;
    let sent = villager_at(&mut world, 99, 104);
    world.issue_move(sent, there).unwrap();
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.villager_post_tick(walker), None);
    assert!(restored.villager_post_tick(sent).is_some());
}

/// A villager whose House is finished, and nothing else is left to build.
fn builder_at_rest() -> (GameWorld, EntityId) {
    let mut world = seated();
    let builder = villager_at(&mut world, 99, 100);
    let site = house(&mut world, 101);
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    for _ in 0..4_000 {
        world.advance();
        if world.building(site).unwrap().is_complete() {
            break;
        }
    }
    advance(&mut world, 5);
    assert_eq!(job(&world, builder), None);
    (world, builder)
}

/// Seen in the owner's game: three builders finished a mill, and the farm
/// placed beside them seconds later waited for its sower from far away.
#[test]
fn a_builder_at_rest_joins_a_new_foundation_whose_own_builder_is_far_away() {
    let (mut world, builder) = builder_at_rest();
    let stander = villager_at(&mut world, 99, 104);
    advance(&mut world, 200);
    assert_eq!((job(&world, builder), job(&world, stander)), (None, None));
    let far = villager_at(&mut world, 150, 100);
    let near = house(&mut world, 112);
    world.issue_construct(PlayerId(0), &[far], near).unwrap();
    advance(&mut world, 5);
    assert_eq!(job(&world, far), Some(near));
    assert_eq!(job(&world, builder), Some(near));
    assert_eq!(job(&world, stander), None, "it was not building before");
}

/// It chopped wood before the House and still carries it: it builds all the same.
#[test]
fn a_builder_at_rest_with_a_load_joins_a_new_foundation() {
    let (mut world, builder) = builder_at_rest();
    let index = world.lookup[&builder];
    world.units[index].state.carried = Some(crate::CarriedResource {
        kind: ResourceKind::Wood,
        amount: 4,
    });
    world.units[index].state.task = UnitTask::Carrying;
    let near = house(&mut world, 112);
    advance(&mut world, 5);
    assert_eq!(job(&world, builder), Some(near));
}

/// Its owner cancels the House and places another one later, or while the
/// builder still walks to the first with wood in hand.
#[test]
fn a_builder_whose_foundation_was_cancelled_joins_the_next_one() {
    for (load, before, after) in [(None, 150, 5), (Some(4), 1, 150)] {
        let mut world = seated();
        let builder = villager_at(&mut world, 99, 100);
        let index = world.lookup[&builder];
        world.units[index].state.carried = load.map(|amount| crate::CarriedResource {
            kind: ResourceKind::Wood,
            amount,
        });
        let site = house(&mut world, 104);
        world
            .issue_construct(PlayerId(0), &[builder], site)
            .unwrap();
        advance(&mut world, 5);
        world.issue_cancel_construction(PlayerId(0), site).unwrap();
        advance(&mut world, before);
        assert_eq!(job(&world, builder), None);
        let far = villager_at(&mut world, 150, 100);
        let near = house(&mut world, 112);
        world.issue_construct(PlayerId(0), &[far], near).unwrap();
        advance(&mut world, after);
        assert_eq!(job(&world, builder), Some(near), "load {load:?}");
    }
}

/// A Vassal staffs what it places: the owner's builder stays where it is.
#[test]
fn a_builder_at_rest_leaves_an_offices_foundation_to_its_crew() {
    let (mut world, builder) = builder_at_rest();
    let far = villager_at(&mut world, 150, 100);
    let near = house(&mut world, 112);
    world.issue_construct(PlayerId(0), &[far], near).unwrap();
    let office = Some(EntityId(999_999));
    world.economy.dispatch.sites.insert(near, office);
    advance(&mut world, 5);
    assert_eq!(job(&world, builder), None);
}

/// Stopped by its owner after the work, it stays.
#[test]
fn a_builder_its_owner_stopped_after_the_work_does_not_join() {
    let (mut world, builder) = builder_at_rest();
    world.issue_stop(PlayerId(0), builder).unwrap();
    let far = villager_at(&mut world, 150, 100);
    let near = house(&mut world, 112);
    world.issue_construct(PlayerId(0), &[far], near).unwrap();
    advance(&mut world, 5);
    assert_eq!(job(&world, builder), None);
}

/// The sites stand too far apart for an idle villager to find the next one.
#[test]
fn a_loaded_builder_goes_on_to_the_sites_queued_behind_the_current_one() {
    let mut saved = seated();
    let builder = villager_at(&mut saved, 99, 100);
    let sites = [101, 145, 189].map(|x| house(&mut saved, x));
    saved
        .issue_construct(PlayerId(0), &[builder], sites[0])
        .unwrap();
    let task = saved.economy.builders.get_mut(&builder).unwrap();
    task.queue.extend_from_slice(&sites[1..]);
    advance(&mut saved, 5);
    let snapshot = saved.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(job(&loaded, builder), Some(sites[0]));
    for site in sites {
        finish(&mut loaded, site, 6_000);
    }
}

/// The first site is gone from a damaged or cut save: the next one is built.
#[test]
fn a_loaded_builder_whose_site_is_refused_starts_with_the_next_one() {
    let mut saved = seated();
    let builder = villager_at(&mut saved, 99, 100);
    let sites = [101, 145].map(|x| house(&mut saved, x));
    saved
        .issue_construct(PlayerId(0), &[builder], sites[0])
        .unwrap();
    let task = saved.economy.builders.get_mut(&builder).unwrap();
    task.queue.extend_from_slice(&sites[1..]);
    let mut snapshot = saved.snapshot([0; 32]).unwrap();
    snapshot.buildings.retain(|b| b.id != sites[0]);
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(job(&loaded, builder), Some(sites[1]));
}

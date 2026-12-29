//! Nearby foundations call resting builders, not idle gatherers.
use super::super::{buildings::*, *};
use aoe_core::TileRect;

mod parked;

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

/// Both kinds of idle villager stay put after loading a game.
#[test]
fn a_stopped_villager_stays_stopped_after_a_load() {
    for stopped in [true, false] {
        let mut world = seated();
        let villager = villager_at(&mut world, 99, 100);
        if stopped {
            world.issue_stop(PlayerId(0), villager).unwrap();
        }
        house(&mut world, 104);
        let snapshot = world.snapshot([0; 32]).unwrap();
        let mut restored = GameWorld::new(world.config()).unwrap();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        restored.set_human_seats(&[PlayerId(0)]);
        advance(&mut restored, 100);
        assert_eq!(restored.villager_posted(villager), stopped);
        assert_eq!(job(&restored, villager), None, "stopped: {stopped}");
    }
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

/// As when his save opens: the site was placed long ago, the villager is idle.
#[test]
fn a_lone_foundation_does_not_recruit_an_idle_villager() {
    for x in [104, 120, 140] {
        let mut world = seated();
        let idle = villager_at(&mut world, 99, 100);
        house(&mut world, x);
        advance(&mut world, 5);
        assert_eq!(job(&world, idle), None, "site at {x}");
    }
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

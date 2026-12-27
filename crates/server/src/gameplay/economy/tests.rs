use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_protocol::UnitTask;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A corpse whose task was rewritten after death still reaches the wire as Dying.
#[test]
fn a_body_at_zero_hp_is_always_dying_on_the_wire() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = world
        .spawn_kind(PlayerId(0), aoe_simulation::UnitKind::Militia, at(30, 30))
        .unwrap();
    let mut body = world.unit(id).unwrap();
    body.hp = 0;
    body.task = aoe_simulation::UnitTask::Idle;
    body.moving = true;
    body.attack_target = Some(id);
    let state = unit_state(&world, &body);
    assert_eq!(state.task, UnitTask::Dying);
    assert!(!state.moving && state.attack_target.is_none());
}

#[test]
fn worker_activity_ignores_stale_moving_and_gathering_tasks_without_orders() {
    use aoe_simulation::UnitTask as SimTask;
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let villager = world.spawn_villager(PlayerId(0), at(30, 30)).unwrap();
    for task in [SimTask::Moving, SimTask::Gathering, SimTask::Carrying] {
        let unit = aoe_simulation::GameUnit {
            task,
            ..world.unit(villager).unwrap()
        };
        assert_eq!(unit_state(&world, &unit).task, UnitTask::Idle);
    }
    world.issue_move(villager, at(40, 30)).unwrap();
    world.advance();
    assert_eq!(
        unit_state(&world, &world.unit(villager).unwrap()).task,
        UnitTask::Moving
    );
}

#[test]
fn a_camera_can_prove_admission_but_never_skips_an_overflow() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let owner = PlayerId(0);
    let primary = world
        .initialize_village(owner, TileCoord::new(200, 200))
        .unwrap();
    let other = PlayerId(1);
    let scout = world.spawn_unit(other, at(10, 10)).unwrap();
    for x in 40..110 {
        world.spawn_unit(other, at(x, 70)).unwrap();
    }
    world.advance();
    let region = TileRect::new(TileCoord::new(0, 0), TileCoord::new(20, 20));
    assert_eq!(world.query_candidate_count(region), 1);
    let limit = world.player_units(owner).len() + 1;
    let visible = query_units(&world, region, primary, owner).len();
    assert_eq!(view_bound(&world, owner, region), limit);
    world.spawn_unit(owner, at(230, 230)).unwrap();
    assert_eq!(view_bound(&world, owner, region), limit + 1);
    assert_eq!(
        query_units(&world, region, primary, owner).len(),
        visible + 1
    );
    // The primary unit also stands inside the camera. The bound counts it
    // twice, so admission at a limit of one must use the exact query.
    assert!(world.player_economy(other).is_none());
    assert_eq!(query_units(&world, region, scout, other).len(), 1);
    assert_eq!(view_bound(&world, other, region), 2);
    for camera in [
        region,
        TileRect::new(TileCoord::new(-1, -2), TileCoord::new(96, 95)),
    ] {
        for (player, id) in [(owner, primary), (other, scout)] {
            let actual = query_units(&world, camera, id, player);
            let mut expected = world.query(camera).0;
            expected.extend(world.units().filter(|u| {
                if player == owner {
                    u.player == owner
                } else {
                    u.id == id
                }
            }));
            expected.sort_unstable_by_key(|u| u.id);
            expected.dedup_by_key(|u| u.id);
            expected.retain(|u| world.unit_visible_to(u.player, u.id));
            assert_eq!(actual, expected);
            for limit in 0..=world.units().len() {
                if view_bound(&world, player, camera) <= limit {
                    assert!(actual.len() <= limit);
                }
            }
        }
    }
}

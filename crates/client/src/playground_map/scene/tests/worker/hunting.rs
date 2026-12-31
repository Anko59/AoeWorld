use super::*;

#[wasm_bindgen_test]
fn hunt_work_poses_play_only_in_reach_and_never_while_a_route_is_planned() {
    use crate::unit_visuals::{Pose, unit_pose};
    use aoe_core::FIXED_SUBUNITS_PER_TILE as TILE;
    use aoe_protocol::{AnimalKind, AnimalState, AnimalTask};
    let animal = |kind, x: i32, hp| AnimalState {
        id: EntityId(9),
        kind,
        owner: Some(PlayerId(0)),
        hp,
        position: WorldPosition::new(x, 0),
        task: AnimalTask::Idle,
        food_remaining: 100,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    };
    let mut u = villager(UnitTask::Hunting, None);
    u.hunt_target = Some(EntityId(9));
    // Bow reach is four tiles: a deer six tiles away is not shot at.
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Deer, 6 * TILE, 5))),
        Pose::HunterStand
    );
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Deer, 4 * TILE, 5))),
        Pose::HunterAttack
    );
    u.planning = true;
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Deer, 4 * TILE, 5))),
        Pose::HunterStand
    );
    u.planning = false;
    u.task = UnitTask::Attacking;
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Wolf, 4 * TILE, 25))),
        Pose::VillagerStand
    );
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Wolf, TILE, 25))),
        Pose::VillagerAttack
    );
    // A shepherd kills only beside its sheep, then carves the carcass.
    u.task = UnitTask::Shepherding;
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Sheep, 3 * TILE, 7))),
        Pose::ShepherdStand
    );
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Sheep, TILE, 7))),
        Pose::VillagerAttack
    );
    // No living animal is carved, however many blows it takes.
    for task in [UnitTask::Shepherding, UnitTask::Gathering] {
        u.task = task;
        for kind in [
            AnimalKind::WaterBuffalo,
            AnimalKind::CowA,
            AnimalKind::Elephant,
        ] {
            let pose = unit_pose(&u, Some(&animal(kind, TILE, 1)));
            assert_ne!(pose, Pose::Butcher, "{kind:?} {task:?}");
            assert_ne!(pose, Pose::ShepherdWork, "{kind:?} {task:?}");
        }
    }
    u.task = UnitTask::Shepherding;
    let mut coming = animal(AnimalKind::WaterBuffalo, TILE, 14);
    coming.moving = true;
    assert_eq!(unit_pose(&u, Some(&coming)), Pose::ShepherdStand);
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Sheep, TILE, 0))),
        Pose::Butcher
    );
    u.task = UnitTask::Hunting;
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Deer, 4 * TILE, 0))),
        Pose::HunterStand
    );
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Deer, TILE, 0))),
        Pose::Butcher
    );
    u.task = UnitTask::Shepherding;
    u.moving = true;
    assert_eq!(
        unit_pose(&u, Some(&animal(AnimalKind::Sheep, 3 * TILE, 7))),
        Pose::ShepherdWalk
    );
}

#[wasm_bindgen_test]
async fn edible_carcasses_hold_the_surface_frame_after_the_fall() {
    use super::super::{review_tests as review, units};
    use aoe_core::{Tick, TileCoord};
    use aoe_protocol::{AnimalKind, AnimalState, AnimalTask};

    let scene = review::contact_scene();
    let mut client = review::client(&scene).await;
    client.units.clear();
    let id = EntityId(9);
    for kind in [AnimalKind::Sheep, AnimalKind::Deer, AnimalKind::Boar] {
        client.village.animals = vec![AnimalState {
            id,
            kind,
            owner: Some(PlayerId(0)),
            hp: 0,
            position: WorldPosition::from_tile_center(TileCoord::new(283, 604)).unwrap(),
            task: AnimalTask::Carcass,
            food_remaining: 80,
            target: None,
            facing: 4,
            moving: false,
            death_tick: Some(Tick(1)),
        }];
        for tick in [200, 2_000] {
            client.village.tick = tick;
            client.village.wildlife_tick = tick;
            let unit = units(&client, &scene)
                .into_iter()
                .find(|unit| unit.id == id)
                .unwrap();
            assert_eq!(unit.facing, 12, "{kind:?} maintains its native direction");
            assert_eq!(unit.visual.damage_stage(), 0, "{kind:?}");
            assert_eq!(
                unit.elevation_meters,
                scene.height(unit.position).unwrap() as f32,
            );
        }
    }
    client.canvas.remove();
}

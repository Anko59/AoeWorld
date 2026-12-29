//! Construction speed, builders and palisade walls.
use super::{buildings::*, *};

mod approach;
mod camps;
mod continuation;
mod crowd;
mod eject;
mod idle_hands;
mod next_foundation;
mod over_walls;
mod own_farm;
mod placement_groups;
fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

#[test]
fn right_click_repairs_a_damaged_own_building_and_releases_the_builder() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    finish(&mut world, house, 700);
    world.building_mut(house).unwrap().hp -= 20;
    let mut replay = village().0;
    let replay_builder = villager_at(&mut replay, 99, 100);
    let replay_house = replay
        .issue_build(
            PlayerId(0),
            &[replay_builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    finish(&mut replay, replay_house, 700);
    replay.building_mut(replay_house).unwrap().hp -= 20;
    world
        .issue_construct(PlayerId(0), &[builder], house)
        .unwrap();
    replay
        .issue_construct(PlayerId(0), &[replay_builder], replay_house)
        .unwrap();
    for _ in 0..40 {
        world.advance();
        replay.advance();
        assert_eq!(world.canonical_hash(), replay.canonical_hash());
        assert_eq!(
            world.remembered_building(PlayerId(0), house).unwrap().hp,
            world.building(house).unwrap().hp,
            "repair HP reaches the subscribed building view"
        );
    }
    let state = world.building(house).unwrap();
    assert_eq!(state.hp, state.max_hp);
    assert_eq!(state.progress_permille(), 1000);
    assert_eq!(world.unit(builder).unwrap().task, UnitTask::Idle);
}

fn palisade(
    world: &mut GameWorld,
    builders: &[EntityId],
    from: TileCoord,
    to: TileCoord,
) -> Result<Vec<EntityId>, EconomyError> {
    world.issue_build_wall(
        PlayerId(0),
        builders,
        BuildingKind::PalisadeWall,
        from,
        to,
        false,
    )
}

fn wall_ring(world: &mut GameWorld, builders: &[EntityId]) -> Vec<EntityId> {
    let mut ids = Vec::new();
    for (from, to) in [
        (at(100, 100), at(104, 100)),
        (at(104, 101), at(104, 104)),
        (at(103, 104), at(100, 104)),
        (at(100, 103), at(100, 101)),
    ] {
        ids.extend(palisade(world, builders, from, to).unwrap());
    }
    ids
}

#[test]
fn a_completed_palisade_ring_blocks_pathing_in_both_directions() {
    let (mut world, _, _) = village();
    let inside = villager_at(&mut world, 102, 102);
    let builders = [
        villager_at(&mut world, 97, 97),
        villager_at(&mut world, 107, 107),
        villager_at(&mut world, 97, 107),
    ];
    let ids = wall_ring(&mut world, &builders);
    assert_eq!(ids.len(), 16);
    let mut ticks = 0;
    while !ids
        .iter()
        .all(|id| world.building(*id).unwrap().is_complete())
    {
        world.advance();
        ticks += 1;
        if ticks >= 3000 {
            let left: Vec<_> = ids
                .iter()
                .filter(|id| !world.building(**id).unwrap().is_complete())
                .map(|id| {
                    let b = world.building(*id).unwrap();
                    (b.footprint.min, b.progress_permille())
                })
                .collect();
            let crew: Vec<_> = builders
                .iter()
                .map(|id| {
                    let u = world.unit(*id).unwrap();
                    (u.position.tile_floor(), u.task)
                })
                .collect();
            panic!("ring unfinished after {ticks} ticks: {left:?}; builders {crew:?}");
        }
    }
    for id in &ids {
        let wall = world.building(*id).unwrap();
        assert!(!world.tile_passable(wall.footprint.min));
    }
    let outside = WorldPosition::from_tile_center(at(110, 102)).unwrap();
    assert_eq!(
        world.issue_move(inside, outside),
        Err(GameWorldError::Unreachable),
        "no route out of a closed ring"
    );
    // From outside the order may be accepted (the planner only learns later
    // that the goal is sealed), but the villager never gets in.
    let _ = world.issue_move(
        builders[0],
        WorldPosition::from_tile_center(at(102, 102)).unwrap(),
    );
    for _ in 0..1500 {
        world.advance();
        let tile = world.unit(builders[0]).unwrap().position.tile_floor();
        assert!(
            !(101..=103).contains(&tile.x) || !(101..=103).contains(&tile.y),
            "entered the sealed ring at {tile:?}"
        );
    }
    let around = WorldPosition::from_tile_center(at(110, 100)).unwrap();
    assert!(world.issue_move(builders[0], around).is_ok());
}

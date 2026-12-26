//! Construction speed, builders and palisade walls.
use super::{buildings::*, *};

mod approach;
mod camps;
mod chunk_edge;
mod continuation;
mod crowd;
mod eject;
mod idle_hands;
mod next_foundation;
mod orders;
mod over_walls;
mod own_farm;
mod placement_groups;
mod streets;
mod timers;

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

#[test]
fn builders_walk_to_the_foundation_before_adding_progress() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 90, 100);
    fixture::survey(&mut world, PlayerId(0), at(100, 100), 0);
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::Outpost,
            at(100, 100),
            false,
        )
        .unwrap();
    advance(&mut world, 20);
    assert_eq!(world.building(id).unwrap().progress_permille(), 0);
    assert_eq!(world.unit(builder).unwrap().task, UnitTask::Moving);
    // Ten tiles at 0.8 tiles/s, then 300 ticks of work.
    let ticks = finish(&mut world, id, 1000) + 20;
    assert!((300 + 200..=300 + 260).contains(&ticks), "{ticks}");
    let tile = world.unit(builder).unwrap().position.tile_floor();
    assert!(tile.x.abs_diff(100) <= 1 && tile.y.abs_diff(100) <= 1);
}

#[test]
fn construction_adds_hit_points_without_healing_combat_damage() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    advance(&mut world, 250);
    let before = world.building(id).unwrap().hp;
    world.building_mut(id).unwrap().hp = before - 100;
    world.advance();
    let after = world.building(id).unwrap().hp;
    assert!(after < before, "damage stays: {after} vs {before}");
    finish(&mut world, id, 700);
    let house = world.building(id).unwrap();
    assert!(house.is_complete());
    // A foundation starts at 1 HP, so full work ends at max - 100 + 1.
    assert_eq!(house.hp, house.max_hp - 99, "completion does not heal");
}

#[test]
fn construct_orders_reject_complete_foreign_and_missing_buildings() {
    let (mut world, _, center) = village();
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
    let other = villager_at(&mut world, 99, 101);
    let stranger = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(at(30, 30)).unwrap(),
        )
        .unwrap();
    let before = world.canonical_hash();
    for (player, builders, target, expected) in [
        (
            PlayerId(0),
            vec![other],
            center,
            EconomyError::AlreadyComplete,
        ),
        (
            PlayerId(0),
            vec![other],
            EntityId(9999),
            EconomyError::UnknownEntity,
        ),
        (PlayerId(1), vec![stranger], house, EconomyError::NotOwner),
        (PlayerId(0), vec![stranger], house, EconomyError::NotOwner),
        (PlayerId(0), vec![], house, EconomyError::OrderTooLarge),
    ] {
        assert_eq!(
            world.issue_construct(player, &builders, target),
            Err(expected)
        );
        assert_eq!(world.canonical_hash(), before);
    }
    finish(&mut world, house, 700);
    assert_eq!(
        world.issue_construct(PlayerId(0), &[other], house),
        Err(EconomyError::AlreadyComplete)
    );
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

#[test]
fn a_construction_order_adds_storage_before_the_builder_arrives() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 90, 100);
    fixture::survey(&mut world, PlayerId(0), at(100, 100), 0);
    let before = world.retained_memory_bytes();
    let site = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::Outpost,
            at(100, 100),
            false,
        )
        .unwrap();
    let ordered = world.retained_memory_bytes();
    assert!(ordered["construction"] > before["construction"]);
    assert_eq!(world.building(site).unwrap().progress_permille(), 0);
    assert_eq!(ordered, world.retained_memory_bytes());
}

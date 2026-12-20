//! Count the completion membership kernel, not shared-host wall time. This
//! synthetic job set is not a full 100-player movement/performance qualification.
use super::*;
use aoe_core::{Seed, WorldConfig};
use std::collections::BTreeMap;

#[test]
fn paid_foundation_clears_friendly_bystanders_while_every_builder_is_busy() {
    let mut world = GameWorld::new(WorldConfig::new(64, 64, Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    let active = world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(11, 10, 2, 2),
            false,
        )
        .unwrap();
    let worker = world
        .spawn_villager(player, position(TileCoord::new(10, 10)).unwrap())
        .unwrap();
    world.economy.builders.insert(
        worker,
        BuildTask {
            building: active,
            works_repair: false,
            attempts: 0,
            queue: Vec::new(),
        },
    );
    let tile = TileCoord::new(20, 20);
    let at = position(tile).unwrap();
    let bystander = world.spawn_militia(player, at).unwrap();
    let queued = world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(tile.x, tile.y, 2, 2),
            false,
        )
        .unwrap();
    world.queue_foundations(&[queued], None);

    let mut changed = Vec::new();
    world.dispatch_construction(&mut changed);

    assert_ne!(world.unit(bystander).unwrap().position, at);
    assert_eq!(changed, [bystander]);
    assert_eq!(world.economy.builders[&worker].building, active);
    assert_eq!(world.economy.builders.assigned_count(queued), 0);
}

#[test]
fn completion_membership_visits_only_builders_of_the_completed_sites() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let mut completed = BTreeMap::new();
    for player in 0..100_u16 {
        for slot in 0..200_u32 {
            let builder = EntityId(u32::from(player) * 200 + slot);
            let building = EntityId(20_000 + builder.0);
            world.economy.builders.insert(
                builder,
                BuildTask {
                    building,
                    works_repair: false,
                    attempts: 0,
                    queue: Vec::new(),
                },
            );
            completed.insert(
                building,
                (
                    PlayerId(player),
                    BuildingKind::Farm,
                    TileRect::from_xywh(100, 100, 3, 3),
                ),
            );
        }
    }
    let unrelated = EntityId(40_000);
    world.economy.builders.insert(
        unrelated,
        BuildTask {
            building: EntityId(40_001),
            works_repair: false,
            attempts: 0,
            queue: Vec::new(),
        },
    );
    // No live actors are needed to exercise membership lookup and release.
    continuation::COMPLETION_VISITS.with(|visits| visits.set(0));
    let mut changed = Vec::new();
    world.finish_builders(&completed, &mut changed);
    assert_eq!(changed.len(), 20_000);
    assert_eq!(
        world.economy.builders.keys().copied().collect::<Vec<_>>(),
        [unrelated]
    );
    continuation::COMPLETION_VISITS.with(|visits| assert_eq!(visits.get(), 20_000));
}

#[test]
fn regrowth_showcase_replays_real_growth_in_a_fixed_frame() {
    use crate::{AnimalKind, BehaviourScene};
    let living_deer = |world: &GameWorld| {
        world
            .animals()
            .filter(|a| a.kind == AnimalKind::Deer && a.hp > 0)
            .count()
    };
    for tick_hz in [10, 20] {
        let (mut world, _) =
            GameWorld::behaviour_demo(Seed(7), BehaviourScene::Regrowth(tick_hz)).unwrap();
        assert_eq!(world.config().tick_hz, tick_hz);
        let trees = world.starting_resources();
        let live_trees = |world: &GameWorld| {
            trees
                .iter()
                .filter(|tree| {
                    world
                        .resource_remaining(tree.id)
                        .is_some_and(|left| left > 0)
                })
                .count()
        };
        assert_eq!((living_deer(&world), live_trees(&world)), (3, 8));
        for _ in 0..120 * tick_hz {
            world.advance();
        }
        assert_eq!((living_deer(&world), live_trees(&world)), (3, 8));
        for _ in 0..120 * tick_hz {
            world.advance();
        }
        assert_eq!((living_deer(&world), live_trees(&world)), (4, 8));
        for (interval, expected) in [(660, 12), (120, 16)] {
            for _ in 0..interval * tick_hz {
                world.advance();
            }
            assert_eq!(live_trees(&world), expected);
        }
    }
}

#[test]
fn finished_builders_continue_nearby_or_follow_an_explicit_distant_queue() {
    for (queued, nearby) in [(false, false), (false, true), (true, false)] {
        let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
        let player = PlayerId(0);
        let completed = TileRect::from_xywh(16, 16, 2, 2);
        let previous = world
            .insert_building(player, BuildingKind::House, completed, true)
            .unwrap();
        let distant = world
            .insert_building(
                player,
                BuildingKind::House,
                TileRect::from_xywh(42, 16, 2, 2),
                false,
            )
            .unwrap();
        let next = nearby.then(|| {
            world
                .insert_building(
                    player,
                    BuildingKind::House,
                    TileRect::from_xywh(16, 24, 2, 2),
                    false,
                )
                .unwrap()
        });
        let worker = world
            .spawn_villager(player, position(TileCoord::new(16, 18)).unwrap())
            .unwrap();
        world.economy.builders.insert(
            worker,
            BuildTask {
                building: previous,
                works_repair: false,
                attempts: 0,
                queue: if queued { vec![distant] } else { Vec::new() },
            },
        );
        world.finish_builders(
            &BTreeMap::from([(previous, (player, BuildingKind::House, completed))]),
            &mut Vec::new(),
        );
        world.queue_foundations(&[distant], None);
        world.dispatch_construction(&mut Vec::new());
        assert_eq!(
            world.economy.builders.get(&worker).map(|job| job.building),
            if queued { Some(distant) } else { next },
        );
    }
}

#[test]
fn finished_builders_join_a_nearby_foundation_that_already_has_a_crew() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    let completed = TileRect::from_xywh(16, 16, 2, 2);
    let previous = world
        .insert_building(player, BuildingKind::House, completed, true)
        .unwrap();
    let near = world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(22, 16, 2, 2),
            false,
        )
        .unwrap();
    let spot = |x| position(TileCoord::new(x, 18)).unwrap();
    let worker = world.spawn_villager(player, spot(16)).unwrap();
    let crew = world.spawn_villager(player, spot(21)).unwrap();
    // Almost done, so the dispatch limit of one is already met by `crew`.
    let total = world.economy.buildings[&near].work_total;
    world.economy.buildings.get_mut(&near).unwrap().work_done = total - 1;
    assert!(world.assign_builders(&[crew], |_| near));
    let limit = world.automatic_builder_limit(&world.economy.buildings[&near]);
    assert!(world.economy.builders.assigned_count(near) >= limit);
    world.economy.builders.insert(
        worker,
        BuildTask {
            building: previous,
            works_repair: false,
            attempts: 0,
            queue: Vec::new(),
        },
    );
    world.finish_builders(
        &BTreeMap::from([(previous, (player, BuildingKind::House, completed))]),
        &mut Vec::new(),
    );
    assert_eq!(
        world.economy.builders.get(&worker).map(|job| job.building),
        Some(near)
    );
}

#[test]
fn a_finishing_builder_skips_a_foundation_whose_contacts_are_all_held() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    let completed = TileRect::from_xywh(16, 16, 2, 2);
    let previous = world
        .insert_building(player, BuildingKind::House, completed, true)
        .unwrap();
    let full_rect = TileRect::from_xywh(22, 16, 2, 2);
    let full = world
        .insert_building(player, BuildingKind::House, full_rect, false)
        .unwrap();
    let open = world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(16, 25, 2, 2),
            false,
        )
        .unwrap();
    // A worker stands on every contact tile of the nearer foundation.
    for tile in perimeter(full_rect) {
        world
            .spawn_villager(player, position(tile).unwrap())
            .unwrap();
    }
    let worker = world
        .spawn_villager(player, position(TileCoord::new(16, 18)).unwrap())
        .unwrap();
    world.economy.builders.insert(
        worker,
        BuildTask {
            building: previous,
            works_repair: false,
            attempts: 0,
            queue: Vec::new(),
        },
    );
    world.finish_builders(
        &BTreeMap::from([(previous, (player, BuildingKind::House, completed))]),
        &mut Vec::new(),
    );
    assert_eq!(
        world.economy.builders.get(&worker).map(|job| job.building),
        Some(open),
        "the nearer foundation has no free contact, so the builder takes the next"
    );
    assert_eq!(world.economy.builders.assigned_count(full), 0);
}

#[test]
fn a_builder_who_finishes_an_unstaffed_farm_farms_it_instead_of_another_foundation() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    let completed = TileRect::from_xywh(16, 16, 2, 2);
    let farm = world
        .insert_building(player, BuildingKind::Farm, completed, true)
        .unwrap();
    let near = world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(22, 16, 2, 2),
            false,
        )
        .unwrap();
    let worker = world
        .spawn_villager(player, position(TileCoord::new(16, 18)).unwrap())
        .unwrap();
    world.economy.builders.insert(
        worker,
        BuildTask {
            building: farm,
            works_repair: false,
            attempts: 0,
            queue: Vec::new(),
        },
    );
    world.finish_builders(
        &BTreeMap::from([(farm, (player, BuildingKind::Farm, completed))]),
        &mut Vec::new(),
    );
    assert_ne!(
        world.economy.builders.get(&worker).map(|job| job.building),
        Some(near),
        "the farm keeps its builder as farmer"
    );
    assert!(world.gathering_kind(worker).is_some());
}

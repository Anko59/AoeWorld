//! Count the completion membership kernel, not shared-host wall time. This
//! synthetic job set is not a full 100-player movement/performance qualification.
use super::*;
use aoe_core::{Seed, WorldConfig};

mod crews;
mod marches;
mod places;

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
                TileRect::from_xywh(60, 16, 2, 2),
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
            &IdMap::from([(previous, (player, BuildingKind::House, completed))]),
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
    // A worker stands on every place round the nearer foundation.
    let places = world.work_places(UnitKind::Villager, full_rect);
    for &at in &places.inner {
        world.spawn_villager(player, at).unwrap();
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
        &IdMap::from([(previous, (player, BuildingKind::House, completed))]),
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
fn a_builder_who_finishes_a_farm_farms_it_when_no_foundation_is_near() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    let completed = TileRect::from_xywh(16, 16, 2, 2);
    let farm = world
        .insert_building(player, BuildingKind::Farm, completed, true)
        .unwrap();
    let far = world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::from_xywh(60, 16, 2, 2),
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
        &IdMap::from([(farm, (player, BuildingKind::Farm, completed))]),
        &mut Vec::new(),
    );
    assert_ne!(
        world.economy.builders.get(&worker).map(|job| job.building),
        Some(far),
        "the farm keeps its builder as farmer"
    );
    assert!(world.gathering_kind(worker).is_some());
}

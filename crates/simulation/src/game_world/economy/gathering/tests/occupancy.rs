//! Assignment reservations include workers walking to work and carrying home.
use super::*;
use std::collections::BTreeMap;

fn workers(world: &mut GameWorld, origin: TileCoord, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|i| {
            world
                .spawn_villager(
                    PlayerId(0),
                    position(TileCoord::new(origin.x - 8, origin.y - 2 + i % 5)).unwrap(),
                )
                .unwrap()
        })
        .collect()
}

#[test]
fn carcass_workers_choose_a_neighbour_when_all_work_spots_are_reserved() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let ids = workers(&mut world, TileCoord::new(100, 100), 6);
    let mut animals = Vec::new();
    for x in [100, 104] {
        let animal = world
            .spawn_animal(
                crate::AnimalKind::Deer,
                position(TileCoord::new(x, 100)).unwrap(),
            )
            .unwrap();
        world.strike_animal(animal, ids[0], 255);
        animals.push(animal);
    }
    for _ in 0..20 {
        world.advance();
    }
    for id in &ids {
        world.begin_carcass_gather(*id, animals[0]).unwrap();
    }
    let mut targets = BTreeMap::<EntityId, usize>::new();
    for id in ids {
        *targets
            .entry(world.economy.gatherers[&id].animal.unwrap())
            .or_default() += 1;
    }
    assert_eq!(targets.len(), 2);
    assert!(targets.values().all(|n| *n <= 4));
}

#[test]
fn a_returning_hunter_replaces_a_carcass_whose_work_tiles_became_blocked() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let hunter = world
        .spawn_villager(PlayerId(0), position(TileCoord::new(97, 100)).unwrap())
        .unwrap();
    let mut animals = Vec::new();
    for x in [100, 104] {
        let animal = world
            .spawn_animal(
                crate::AnimalKind::Deer,
                position(TileCoord::new(x, 100)).unwrap(),
            )
            .unwrap();
        world.strike_animal(animal, hunter, 255);
        animals.push(animal);
    }
    for _ in 0..20 {
        world.advance();
    }
    world.begin_carcass_gather(hunter, animals[0]).unwrap();
    let mut task = world.economy.gatherers.remove(&hunter).unwrap();
    let index = world.lookup[&hunter];
    world.stop_movement(index);
    for point in crate::game_world::movement_step::slots::perimeter_positions(
        TileRect::from_xywh(100, 100, 1, 1),
        crate::UnitKind::Villager,
    ) {
        world.spawn_villager(PlayerId(1), point).unwrap();
    }
    assert!(world.resume_resource(hunter, &mut task));
    assert_eq!(task.animal, Some(animals[1]));
}

#[test]
fn exhausted_cutters_spread_over_free_trees_but_manual_orders_stack() {
    let (mut world, old) = replacement::cleared_work_area(ResourceKind::Wood);
    let mut trees = Vec::new();
    if let Terrain::Map { generator, overlay } = &mut world.terrain {
        for dx in [-2, -4, -6, 2] {
            for dy in [-2, 0, 2] {
                let tile = TileCoord::new(old.tile.x + dx, old.tile.y + dy);
                let node = ResourceNode::starting(tile, old.kind).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                trees.push(node.id);
            }
        }
    }
    let ids = workers(&mut world, old.tile, 6);
    for id in &ids {
        world.issue_gather(PlayerId(0), *id, old.id).unwrap();
    }
    if let Terrain::Map { generator, overlay } = &mut world.terrain {
        overlay
            .deplete(generator, old.id, old.initial_amount)
            .unwrap();
    }
    let mut busiest = 0;
    for _ in 0..900 {
        world.advance();
        let mut counts = BTreeMap::<u64, usize>::new();
        for id in &ids {
            // The depleted tree is left by manual workers; only picks count.
            if let Some(node) = world.gather_target(*id).filter(|n| *n != old.id) {
                *counts.entry(node).or_default() += 1;
            }
        }
        busiest = busiest.max(counts.values().copied().max().unwrap_or(0));
    }
    assert!(
        busiest <= 2,
        "auto-assigned cutters stacked {busiest} on a tree"
    );
    // A deliberate order may still put many cutters on one tree.
    for id in &ids[..5] {
        world.issue_gather(PlayerId(0), *id, trees[0]).unwrap();
    }
    assert!(
        ids[..5]
            .iter()
            .all(|id| world.gather_target(*id) == Some(trees[0]))
    );
}

#[test]
fn six_hunters_cut_one_carcass_beside_a_tree_or_house() {
    for house in [false, true] {
        for kind in [crate::AnimalKind::Deer, crate::AnimalKind::Boar] {
            let (mut world, tree) = replacement::cleared_work_area(ResourceKind::Wood);
            world.set_fog_disabled(true);
            let player = PlayerId(0);
            let at = |x, y| position(TileCoord::new(tree.tile.x + x, tree.tile.y + y)).unwrap();
            if house {
                world.deplete_resource(tree.id, u16::MAX).unwrap();
                world
                    .insert_building(
                        player,
                        crate::BuildingKind::House,
                        TileRect::from_xywh(tree.tile.x, tree.tile.y, 2, 2),
                        true,
                    )
                    .unwrap();
            }
            let animal = world.spawn_animal(kind, at(-1, 0)).unwrap();
            let hunters = [0, 1, 2, 3, 4, 5].map(|i| {
                world
                    .spawn_villager(player, at(-5 - i / 3, i % 3 - 1))
                    .unwrap()
            });
            world.strike_animal(animal, hunters[0], 255);
            world.issue_hunt(player, &hunters, animal).unwrap();
            let mut cutting = [false; 6];
            for _ in 0..18 * world.config.tick_hz {
                world.advance();
                for (id, started) in hunters.iter().zip(&mut cutting) {
                    *started |= world.unit(*id).unwrap().carried.is_some();
                }
                if cutting.iter().all(|started| *started) {
                    break;
                }
            }
            assert_eq!(cutting, [true; 6], "{kind:?}, house={house}");
            if kind == crate::AnimalKind::Deer {
                assert_eq!(world.counters()["deer_loads_started"], 6);
            }
        }
    }
}

#[test]
fn an_unwatched_miner_avoids_a_spot_blocked_during_the_approach() {
    let (mut w, mine) = replacement::cleared_work_area(ResourceKind::Gold);
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.set_human_seats(&[PlayerId(1)]);
    w.insert_building(
        player,
        crate::BuildingKind::MiningCamp,
        TileRect::from_xywh(mine.tile.x - 6, mine.tile.y, 2, 2),
        true,
    )
    .unwrap();
    w.prepare_navigation(&|| false).unwrap();
    let id = workers(&mut w, mine.tile, 1)[0];
    w.issue_gather(player, id, mine.id).unwrap();
    w.advance();
    let task = &w.economy.gatherers[&id];
    assert!(task.remote.is_some());
    let blocked = task.office_spot.unwrap().0.tile_floor();
    w.economy.blocked_tiles.insert(blocked);
    for _ in 0..1_000 {
        w.advance();
        let miner = w.unit(id).unwrap();
        assert_ne!(miner.position.tile_floor(), blocked);
        if miner.task == UnitTask::Gathering {
            assert!(w.at_work_position(id, mine.tile));
            return;
        }
    }
    panic!("worker never reached the open side of the mine");
}

use super::*;

mod bands;
mod enclosure;
use aoe_map::ResourceKind;
use std::collections::{BTreeSet, VecDeque};

fn barren() -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(4096, 4096, Seed(0)).unwrap()).unwrap();
    world.terrain = super::far_orders::prepared_terrain(vec![0; 4], vec![28; 4]);
    world
}

fn connected(
    world: &GameWorld,
    origin: TileCoord,
    center: TileCoord,
    radius: u32,
) -> BTreeSet<TileCoord> {
    let mut seen = BTreeSet::from([origin]);
    let mut queue = VecDeque::from([origin]);
    while let Some(tile) = queue.pop_front() {
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if next.x.abs_diff(center.x) <= radius
                && next.y.abs_diff(center.y) <= radius
                && world.tile_passable(next)
                && world.terrain().crossable(tile, next, world.config())
                && seen.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    seen
}

#[test]
fn barren_start_gets_complete_deterministic_reachable_clusters() {
    let mut a = barren();
    let mut b = barren();
    let start = TileCoord::new(2048, 2048);
    a.initialize_village(PlayerId(0), start).unwrap();
    b.initialize_village(PlayerId(0), start).unwrap();
    assert_eq!(a.canonical_hash(), b.canonical_hash());
    let snapshot = a.resource_snapshot([0; 32]).unwrap();
    assert_eq!(snapshot, b.resource_snapshot([0; 32]).unwrap());
    let footprint = a.buildings().next().unwrap().footprint;
    let center = TileCoord::new(footprint.min.x + 2, footprint.min.y + 2);
    let villager = a
        .units()
        .find(|u| u.kind == crate::UnitKind::Villager)
        .unwrap();
    let reached = connected(&a, villager.position.tile_floor(), center, 18);
    for (kind, low, high) in [
        (ResourceKind::Food, 7, 8),
        (ResourceKind::Gold, 7, 7),
        (ResourceKind::Stone, 5, 5),
        (ResourceKind::Wood, 12, 13),
    ] {
        let count = a
            .starting_resources()
            .iter()
            .filter(|n| n.kind == kind)
            .count();
        assert!((low..=high).contains(&count), "{kind:?}: {count}");
    }
    for node in &a.starting_resources() {
        assert!(!footprint.contains(node.tile));
        assert!(!a.tile_passable(node.tile));
        assert!(
            (u64::from(center.x.abs_diff(node.tile.x)).pow(2)
                + u64::from(center.y.abs_diff(node.tile.y)).pow(2))
                <= 225
        );
        assert!(
            [(0, -1), (-1, 0), (1, 0), (0, 1)]
                .iter()
                .any(|(dx, dy)| reached
                    .contains(&TileCoord::new(node.tile.x + dx, node.tile.y + dy)))
        );
        assert!(a.units().all(|u| u.position.tile_floor() != node.tile));
    }
    let villager = villager.id;
    for node in a.starting_resources() {
        assert!(a.issue_gather(PlayerId(0), villager, node.id).is_ok());
        assert_eq!(a.resource_remaining(node.id), Some(node.initial_amount));
    }
}

#[test]
fn a_real_woodline_is_preferred_and_does_not_get_duplicate_starting_trees() {
    let mut world = barren();
    world.terrain = super::far_orders::prepared_terrain(vec![0; 4], vec![9; 4]);
    let Terrain::Map { generator, .. } = world.terrain() else {
        unreachable!()
    };
    let start = generator
        .forest_opening_center_at(TileCoord::new(2048, 2048))
        .unwrap();
    world.initialize_village(PlayerId(0), start).unwrap();
    let footprint = world.buildings().next().unwrap().footprint;
    let center = TileCoord::new(footprint.min.x + 2, footprint.min.y + 2);
    let Terrain::Map { generator, .. } = world.terrain() else {
        unreachable!()
    };
    assert!((-12_i32..=12).any(|dy| (-12_i32..=12).any(|dx| {
        dx * dx + dy * dy <= 144
            && generator
                .object_at(TileCoord::new(center.x + dx, center.y + dy))
                .is_some_and(|n| n.kind == ResourceKind::Wood)
    })));
    assert!(
        world
            .starting_resources()
            .iter()
            .all(|n| n.kind != ResourceKind::Wood)
    );
}

#[test]
fn invalid_start_coordinates_fail_without_state_changes() {
    let mut world = barren();
    let before = world.canonical_hash();
    for value in [i32::MIN, i32::MAX] {
        assert!(
            world
                .initialize_village(PlayerId(0), TileCoord::new(value, value))
                .is_err()
        );
        assert_eq!(world.canonical_hash(), before);
    }
}

#[test]
fn constrained_start_splits_clusters_without_losing_the_fair_budget() {
    let mut world = barren();
    let center = TileCoord::new(2050, 2050);
    let Terrain::Map { overlay, .. } = &mut world.terrain else {
        unreachable!()
    };
    // Connected two-tile lanes have ample resources space but cannot fit a
    // stamped patch. Preserve a clearing for the TC and its perimeter.
    for y in -36_i32..=36 {
        for x in -36_i32..=36 {
            if x.abs().max(y.abs()) > 3 && x.rem_euclid(5) >= 2 && y.rem_euclid(5) >= 2 {
                overlay
                    .add_footprint(aoe_core::TileRect::from_xywh(
                        center.x + x,
                        center.y + y,
                        1,
                        1,
                    ))
                    .unwrap();
            }
        }
    }
    world
        .initialize_village(PlayerId(0), TileCoord::new(2048, 2048))
        .unwrap();
    let nodes = world.starting_resources();
    for (kind, low, high) in [
        (ResourceKind::Food, 7, 8),
        (ResourceKind::Wood, 12, 13),
        (ResourceKind::Gold, 7, 7),
        (ResourceKind::Stone, 5, 5),
    ] {
        let count = nodes.iter().filter(|n| n.kind == kind).count();
        assert!((low..=high).contains(&count), "{kind:?}: {count}");
    }
    assert_eq!(world.partial_starting_kits(), 0);
}

#[test]
fn natural_starts_vary_by_seed_and_seat_with_tight_resource_bands() {
    let mut layouts = BTreeSet::new();
    let mut berry_shapes = BTreeSet::new();
    let mut boars = BTreeSet::new();
    let mut deer = BTreeSet::new();
    for seed in 0..8 {
        let mut world = barren();
        world.config.seed = Seed(seed);
        for seat in 0..2 {
            world
                .initialize_village(
                    PlayerId(seat),
                    TileCoord::new(1000 + i32::from(seat) * 1000, 2048),
                )
                .unwrap();
        }
        for seat in 0..2 {
            let tc = world
                .buildings()
                .find(|b| b.player == PlayerId(seat))
                .unwrap();
            let center = TileCoord::new(tc.footprint.min.x + 2, tc.footprint.min.y + 2);
            let root = world
                .units()
                .find(|u| u.player == PlayerId(seat) && u.kind == crate::UnitKind::Villager)
                .unwrap()
                .position
                .tile_floor();
            let reached = connected(&world, root, center, 18);
            let nodes: Vec<_> = world
                .starting_resources()
                .into_iter()
                .filter(|n| n.tile.x.abs_diff(center.x) <= 15)
                .collect();
            for (kind, min, max) in [
                (ResourceKind::Food, 7, 8),
                (ResourceKind::Wood, 12, 13),
                (ResourceKind::Gold, 7, 7),
                (ResourceKind::Stone, 5, 5),
            ] {
                let count = nodes.iter().filter(|n| n.kind == kind).count();
                assert!((min..=max).contains(&count), "{kind:?}: {count}");
            }
            let berries: Vec<_> = nodes
                .iter()
                .filter(|n| n.kind == ResourceKind::Food)
                .map(|n| n.tile)
                .collect();
            let min_x = berries.iter().map(|t| t.x).min().unwrap();
            let min_y = berries.iter().map(|t| t.y).min().unwrap();
            berry_shapes.insert(
                berries
                    .iter()
                    .map(|t| (t.x - min_x, t.y - min_y))
                    .collect::<Vec<_>>(),
            );
            for node in &nodes {
                let d2 =
                    node.tile.x.abs_diff(center.x).pow(2) + node.tile.y.abs_diff(center.y).pow(2);
                let band = match node.kind {
                    ResourceKind::Food => 25..=100,
                    ResourceKind::Wood => 9..=225,
                    ResourceKind::Gold | ResourceKind::Stone => 49..=196,
                };
                assert!(band.contains(&d2), "{:?}: {d2}", node.kind);
                assert!(
                    [(0, -1), (-1, 0), (1, 0), (0, 1)]
                        .into_iter()
                        .any(|(x, y)| reached
                            .contains(&TileCoord::new(node.tile.x + x, node.tile.y + y)))
                );
            }
            layouts.insert(
                nodes
                    .iter()
                    .map(|n| (n.kind as u8, n.tile.x - center.x, n.tile.y - center.y))
                    .collect::<Vec<_>>(),
            );
            let animals: Vec<_> = world
                .animals()
                .filter(|a| {
                    a.position.tile_floor().x.abs_diff(center.x) <= 24
                        && a.kind != crate::AnimalKind::Wolf
                })
                .collect();
            let count = |kind| animals.iter().filter(|a| a.kind == kind).count();
            assert!([(8, 3, 6), (7, 4, 4)].contains(&(
                count(crate::AnimalKind::Sheep),
                count(crate::AnimalKind::Boar),
                count(crate::AnimalKind::Deer)
            )));
            boars.insert(count(crate::AnimalKind::Boar));
            deer.insert(count(crate::AnimalKind::Deer));
            let food: u32 = animals.iter().map(|a| u32::from(a.food_remaining)).sum();
            assert!((2620..=2660).contains(&food), "food {food}");
            let reached_animals = connected(&world, root, center, 24);
            let mut sheep_bands = [0; 3];
            for a in animals {
                let tile = a.position.tile_floor();
                let d2 = tile.x.abs_diff(center.x).pow(2) + tile.y.abs_diff(center.y).pow(2);
                if a.kind == crate::AnimalKind::Sheep {
                    let band = match d2 {
                        9..=64 => 0,
                        100..=196 => 1,
                        225..=400 => 2,
                        _ => panic!("sheep outside a starting band: {tile:?}"),
                    };
                    sheep_bands[band] += 1;
                } else {
                    assert!((81..=225).contains(&d2));
                }
                assert!(
                    reached_animals.contains(&a.position.tile_floor()),
                    "unreachable {:?}",
                    a.kind
                );
            }
            assert!(matches!(sheep_bands, [3 | 4, 2, 2]), "{sheep_bands:?}");
        }
        let mut again = barren();
        again.config.seed = Seed(seed);
        for seat in 0..2 {
            again
                .initialize_village(
                    PlayerId(seat),
                    TileCoord::new(1000 + i32::from(seat) * 1000, 2048),
                )
                .unwrap();
        }
        assert_eq!(
            world.canonical_hash(),
            again.canonical_hash(),
            "seed {seed}"
        );
    }
    assert_eq!(layouts.len(), 16, "every seat and seed has its own layout");
    assert!(
        berry_shapes.len() >= 8,
        "noise must reshape clusters, not just move a fixed shape"
    );
    assert_eq!(boars.len(), 2);
    assert_eq!(deer.len(), 2);
}

#[test]
fn a_kit_that_cannot_be_placed_in_full_still_starts_a_consistent_village() {
    let mut world = barren();
    // Leave room for only two more starting nodes.
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    for n in 0..aoe_map::MAX_STARTING_NODES as i32 - 2 {
        let tile = TileCoord::new(100 + n % 1000, 100 + n / 1000);
        let node = aoe_map::ResourceNode::starting(tile, ResourceKind::Wood).unwrap();
        overlay.insert_starting_resource(generator, node).unwrap();
    }
    assert_eq!(world.partial_starting_kits(), 0);
    world
        .initialize_village(PlayerId(0), TileCoord::new(2048, 2048))
        .unwrap();
    assert_eq!(world.partial_starting_kits(), 1);
    assert!(world.buildings().next().is_some());
    assert!(world.units().any(|u| u.kind == crate::UnitKind::Villager));
    let near: Vec<_> = world
        .starting_resources()
        .into_iter()
        .filter(|n| n.tile.y > 1000)
        .collect();
    assert_eq!(near.len(), 2, "the nodes that fitted are kept");
    // Inserted nodes block movement and the world is internally consistent:
    // they can be snapshotted and restored identically.
    for node in &near {
        assert!(!world.tile_passable(node.tile));
        assert_eq!(world.resource_remaining(node.id), Some(node.initial_amount));
    }
    let saved = world.resource_snapshot([0; 32]).unwrap();
    let mut restored = barren();
    restored
        .restore_resources(&saved, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.resource_snapshot([0; 32]).unwrap(), saved);
}

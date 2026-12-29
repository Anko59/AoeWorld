use super::*;

mod enclosure;
mod fauna;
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
        (ResourceKind::Gold, 4, 4),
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

//! A way round so long that no step may read all of it (#2434).
use super::*;
use aoe_map::{ResourceKind, ResourceNode};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Trees and gold are held by the map, and this one is wide enough.
fn far_site(kind: ResourceKind, neighbours: i32) -> (GameWorld, Vec<ResourceNode>) {
    let mut world = crate::game_world::tests::far_orders::wide_world();
    world.set_fog_disabled(true);
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .add_footprint(TileRect::from_xywh(80, 0, 1, 3_000))
        .unwrap();
    let nodes = (0..=neighbours)
        .map(|n| ResourceNode::starting(TileCoord::new(100 + 2 * n, 10), kind).unwrap())
        .inspect(|&node| overlay.insert_starting_resource(generator, node).unwrap())
        .collect();
    (world, nodes)
}

#[test]
fn one_miner_too_many_takes_the_next_gold_over_a_long_way_round_too() {
    let (mut world, gold) = far_site(ResourceKind::Gold, 1);
    let targets: Vec<_> = (0..=crate::game_world::economy::GOLD_MINERS_PER_TILE)
        .map(|n| {
            let miner = world
                .spawn_kind(PlayerId(0), UnitKind::Villager, at(60, 4 + 2 * n as i32))
                .unwrap();
            assert!(!world.walking_resource_reachable(miner, gold[1].tile));
            world.issue_gather(PlayerId(0), miner, gold[0].id).unwrap();
            world.gather_target(miner)
        })
        .collect();
    let (last, first) = targets.split_last().unwrap();
    assert!(first.iter().all(|&target| target == Some(gold[0].id)));
    assert_eq!(*last, Some(gold[1].id));
}

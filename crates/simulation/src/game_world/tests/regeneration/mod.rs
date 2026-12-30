use super::*;
use aoe_map::{ResourceKind, ResourceNode};

mod forest;
mod regrowth;
mod training;

fn advance(w: &mut GameWorld, seconds: u32) {
    for _ in 0..seconds * w.config().tick_hz {
        w.advance();
    }
}

fn recover_after(w: &mut GameWorld, seconds: u64) {
    w.tick.0 += seconds * u64::from(w.config().tick_hz);
    w.advance_resource_recovery(&mut |_| true);
}

fn tree_line() -> (GameWorld, [ResourceNode; 3]) {
    let (mut w, _) = super::snapshot_roundtrip::flat();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    for y in 10..100 {
        for x in 10..100 {
            let tiles = [0, 1, 2, 3].map(|dx| TileCoord::new(x + dx, y));
            // Also keep the open side and the perimeter away from natural woods.
            if !(y - 1..=y + 1).all(|ny| {
                (x - 1..=x + 3).all(|nx| {
                    generator
                        .tile_and_node_with_cancel(TileCoord::new(nx, ny), &|| false)
                        .unwrap()
                        .is_some_and(|(ground, node)| ground.passable && node.is_none())
                })
            }) {
                continue;
            }
            let trees = [tiles[0], tiles[1], tiles[2]]
                .map(|tile| ResourceNode::starting(tile, ResourceKind::Wood).unwrap());
            for tree in trees {
                overlay.insert_starting_resource(generator, tree).unwrap();
            }
            return (w, trees);
        }
    }
    panic!("fixture needs a clear forest edge");
}

#[test]
fn occupied_ground_defers_regrowth_and_pending_growth_survives_a_save() {
    let (mut w, [_, edge, _]) = tree_line();
    w.deplete_resource(edge.id, edge.initial_amount).unwrap();
    let at = WorldPosition::from_tile_center(edge.tile).unwrap();
    let villager = w.spawn_villager(PlayerId(0), at).unwrap();
    recover_after(&mut w, 899);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = super::snapshot_roundtrip::flat().0;
    restored.set_tick_hz(10);
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    recover_after(&mut restored, 1);
    assert_eq!(restored.resource_remaining(edge.id), Some(0));
    restored.kill_unit(restored.lookup[&villager]);
    advance(&mut restored, 120);
    assert_eq!(restored.resource_remaining(edge.id), Some(10));
}

#[test]
fn a_tree_waits_while_a_unit_overlaps_from_the_adjacent_tile() {
    let (mut world, [_, edge, _]) = tree_line();
    world
        .deplete_resource(edge.id, edge.initial_amount)
        .unwrap();
    let center = WorldPosition::from_tile_center(edge.tile).unwrap();
    let at = WorldPosition::new(center.x, center.y + 520);
    assert_ne!(at.tile_floor(), edge.tile);
    let unit = world.spawn_villager(PlayerId(0), at).unwrap();
    recover_after(&mut world, 900);
    let unit = world.unit(unit).unwrap();
    assert!(world.body_position_clear(unit.kind, unit.position));
    assert_eq!(world.resource_remaining(edge.id), Some(0));
}

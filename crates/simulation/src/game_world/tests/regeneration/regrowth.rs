use super::*;
use aoe_map::ResourceKind;

/// A clear tile on the flat fixture with a starting forage bush (125 food).
fn bush() -> (GameWorld, ResourceNode) {
    let (mut w, _) = super::super::snapshot_roundtrip::flat();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    for y in 10..100 {
        for x in 10..100 {
            let tile = TileCoord::new(x, y);
            let clear = generator
                .tile_and_node_with_cancel(tile, &|| false)
                .unwrap()
                .is_some_and(|(ground, node)| ground.passable && node.is_none());
            if clear {
                let node = ResourceNode::starting(tile, ResourceKind::Food).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                return (w, node);
            }
        }
    }
    panic!("fixture needs a clear tile");
}

fn collision_calls(w: &GameWorld, pass: &str) -> u64 {
    w.pass_counts()
        .into_iter()
        .find_map(|(name, count)| (name == pass).then_some(count.calls))
        .unwrap_or(0)
}

#[test]
fn a_bush_regrowing_from_empty_recloses_its_tile_in_the_path_caches() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, node.initial_amount).unwrap();
    assert_eq!(collision_calls(&w, "collision_opened"), 1);
    let closed_before = collision_calls(&w, "collision_closed");
    recover_after(&mut w, 900);
    assert_eq!(w.resource_remaining(node.id), Some(3));
    assert_eq!(collision_calls(&w, "collision_closed"), closed_before + 1);
}

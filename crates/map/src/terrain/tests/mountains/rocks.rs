use super::*;
use crate::LandscapeChunk;

fn chunks(generator: &MapChunkGenerator, range: std::ops::Range<i32>) -> Vec<LandscapeChunk> {
    range
        .clone()
        .flat_map(|y| range.clone().map(move |x| (x, y)))
        .map(|(x, y)| {
            generator
                .landscape_chunk_with_cancel(x, y, &|| false)
                .expect("chunk")
        })
        .collect()
}

#[test]
fn loose_rock_blocks_its_ground_extent_in_chunks_and_routes() {
    use crate::{CompactChunk, DecorationFamily, EdgePassability, MovementOutcome, find_path};

    let generator = relief(1, 20, |_, _| 300);
    let scenes = chunks(&generator, 2..5);
    let (scene, rock, left, right) = scenes
        .iter()
        .flat_map(|scene| {
            scene
                .decorations
                .iter()
                .filter(|d| d.family == DecorationFamily::Stone)
                .map(move |d| (scene, d.tile))
        })
        .find_map(|(scene, at)| {
            let left = TileCoord::new(at.x - 2, at.y);
            let right = TileCoord::new(at.x + 2, at.y);
            [left, right]
                .into_iter()
                .all(|side| {
                    scene
                        .tiles
                        .iter()
                        .any(|tile| tile.tile == side && tile.terrain.passable)
                        && !scene.resources.iter().any(|r| r.node.tile == side)
                })
                .then_some((scene, at, left, right))
        })
        .expect("a loose rock with clear ground on both sides");

    let mut footprint = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            let at = TileCoord::new(rock.x + dx, rock.y + dy);
            footprint.push(at);
            let visual = generator
                .landscape_point_with_cancel(at, &|| false)
                .unwrap()
                .unwrap();
            let surface = generator
                .landscape_surface_with_cancel(at, &|| false)
                .unwrap()
                .unwrap();
            let (physical, node) = generator
                .tile_and_node_with_cancel(at, &|| false)
                .unwrap()
                .unwrap();
            assert!(
                !physical.passable,
                "rock at {rock:?} leaves {at:?} walkable"
            );
            assert!(node.is_none() && physical.surface.walkable());
            assert_eq!(visual.tile.terrain, physical);
            assert_eq!(surface.tile, visual.tile);
            assert_eq!(
                find_path(&generator, left, at, 64),
                MovementOutcome::InvalidDestination
            );
        }
    }
    assert_eq!(
        generator.edge_between(left, TileCoord::new(rock.x - 1, rock.y)),
        EdgePassability::Blocked
    );
    let physical_chunk = generator
        .physical_chunk_with_cancel(scene.x, scene.y, &|| false)
        .unwrap();
    assert_eq!(physical_chunk.tiles, scene.tiles);
    assert_eq!(
        CompactChunk::encode(scene).unwrap().decode().unwrap(),
        *scene
    );

    assert_eq!(
        find_path(&generator, left, rock, 64),
        MovementOutcome::InvalidDestination
    );
    let MovementOutcome::Path(path) = find_path(&generator, left, right, 64) else {
        panic!("clear ground is reachable past the pile");
    };
    assert!(path.tiles.iter().all(|tile| !footprint.contains(tile)));
}

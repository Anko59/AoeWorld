use super::*;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::{DecorationFamily, LandscapeDecoration};
use aoe_protocol::{Age, BuildingKind, ConstructionState, GameplayBuildingState};

#[wasm_bindgen_test]
fn every_dressing_family_maps_to_scenery_without_mutating_map_authority() {
    let generator = MapChunkGenerator::new([0; 32], 1, 32);
    let chunk = generator
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .unwrap();
    let before = (chunk.tiles.clone(), chunk.resources.clone());
    let dressed = CachedChunk::from(chunk.clone());
    let mut bare = chunk.clone();
    bare.decorations.clear();
    let bare = CachedChunk::from(bare);
    assert_eq!(
        dressed.base_tiles().collect::<Vec<_>>(),
        bare.base_tiles().collect::<Vec<_>>()
    );
    assert_eq!(
        dressed.resources().collect::<Vec<_>>(),
        bare.resources().collect::<Vec<_>>()
    );
    let mut scene = scene::PreparedScene::new(
        Camera {
            center: [16.0; 2],
            zoom: 1.0,
            viewport: [1280.0, 720.0],
            focus_elevation_meters: 0.0,
        },
        Vec::new(),
    );
    // Plants (every family but stone 2 and cliff 3) share one kind
    // and carry their family code; the others carry their orientation.
    // No family maps to trunk/log art: that would read as a tree.
    let plants = [0, 1].into_iter().chain(4..=16).map(|family| (family, 18));
    for (family, kind) in [(2, 17), (3, 16)].into_iter().chain(plants) {
        scene.decorations = (0..4096)
            .map(|tile| SceneDecoration {
                position: [f64::from(tile % 64) + 0.5, f64::from(tile / 64) + 0.5],
                family,
                visual_variant: (tile % 256) as u8,
                orientation: (tile % 8) as u8,
                elevation_meters: 7.0,
            })
            .collect();
        let first = decorations::scenery(&scene).collect::<Vec<_>>();
        assert!(!first.is_empty(), "family {family} has art");
        assert!(first.iter().all(|sprite| sprite.kind == kind
            && sprite.kind >= 16
            && sprite.elevation_meters == 7.0));
        for sprite in &first {
            let source = scene
                .decorations
                .iter()
                .find(|d| d.position == sprite.position)
                .unwrap();
            assert_eq!(sprite.visual_variant, source.visual_variant);
            let expected = if kind == 18 {
                family
            } else {
                source.orientation
            };
            assert_eq!(sprite.visual_family, expected);
            assert_eq!(sprite.id & 1, 1, "scenery namespace");
        }
        let expected = first.iter().map(|s| s.id).collect::<Vec<_>>();
        scene.decorations.reverse();
        let mut reversed = decorations::scenery(&scene)
            .map(|s| s.id)
            .collect::<Vec<_>>();
        reversed.reverse();
        assert_eq!(expected, reversed, "selection is independent of traversal");
        assert_eq!(
            first.len(),
            4096,
            "map density is retained for every family"
        );
        scene.decorations.clear();
        assert_eq!(decorations::scenery(&scene).count(), 0);
    }
    assert_eq!(chunk.tiles, before.0, "passability remains authoritative");
    assert_eq!(chunk.resources, before.1, "dressing is never a resource");
}

#[wasm_bindgen_test]
async fn decoration_under_a_building_footprint_is_excluded_from_for_scene() {
    let scene = scene::PreparedScene::new(
        Camera {
            center: [16.0; 2],
            zoom: 1.0,
            viewport: [1280.0, 720.0],
            focus_elevation_meters: 0.0,
        },
        Vec::new(),
    );
    let mut client = super::super::scene::review_tests::client(&scene).await;
    let Ok(mut chunk) =
        MapChunkGenerator::new([0; 32], 1, 32).landscape_chunk_with_cancel(0, 0, &|| false)
    else {
        assert!(false, "fixture chunk");
        return;
    };
    chunk.decorations = [(10, 10), (12, 9), (7, 11), (20, 20), (13, 13)]
        .into_iter()
        .map(|(x, y)| LandscapeDecoration {
            tile: TileCoord::new(x, y),
            family: DecorationFamily::Shrub,
            variant: 0,
            orientation: 0,
        })
        .collect();
    client
        .terrain_chunks
        .insert((0, 0), CachedChunk::from(chunk));
    // An under-construction building: its foundation must stay clear too.
    client.village.buildings.push(GameplayBuildingState {
        id: EntityId(2),
        player: PlayerId(1),
        kind: BuildingKind::House,
        footprint: TileRect::from_xywh(8, 8, 4, 4),
        construction: ConstructionState::UnderConstruction,
        progress_permille: 0,
        hp: 100,
        max_hp: 100,
        los: 1,
        food_remaining: None,
        production_queue: vec![],
        last_hit: None,
        age: Age::Feudal,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
    });
    let shown = decorations::for_scene(&client, &scene);
    assert!(
        shown.iter().all(|d| d.position != [10.5, 10.5]),
        "decoration under the foundation footprint is excluded"
    );
    assert!(
        [[12.5, 9.5], [7.5, 11.5]]
            .iter()
            .all(|tile| shown.iter().all(|d| d.position != *tile)),
        "plants overhang their tile: the ring around the footprint stays clear"
    );
    assert!(
        [[20.5, 20.5], [13.5, 13.5]]
            .iter()
            .all(|tile| shown.iter().any(|d| d.position == *tile)),
        "decoration outside every footprint remains"
    );
    client.canvas.remove();
}

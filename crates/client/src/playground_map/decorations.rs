//! Scene-only, nonblocking dressing. Never enters resource/depletion state.
use super::*;

pub(super) fn sample(
    decoration: &aoe_map::LandscapeDecoration,
    elevation_meters: f64,
) -> SceneDecoration {
    SceneDecoration {
        position: [
            f64::from(decoration.tile.x) + 0.5,
            f64::from(decoration.tile.y) + 0.5,
        ],
        family: decoration.family as u8,
        visual_variant: decoration.variant,
        orientation: decoration.orientation,
        elevation_meters,
    }
}

/// The visible dressing. Chunks count from beyond the view's edge, because a
/// tall sprite based just outside it reaches in.
pub(super) fn for_scene(client: &Client, scene: &scene::PreparedScene) -> Vec<SceneDecoration> {
    let visible = resident_visible_tiles(client);
    let mut shown = Vec::new();
    for chunk in client.terrain_chunks.values() {
        if !heights::resident_may_be_visible(client, chunk.coordinate()) {
            continue;
        }
        let live;
        let dressing = match client.terrain_patches.dressing(client, chunk) {
            Some(kept) => kept,
            None => {
                live = for_chunk(client, chunk, |world| scene.height(world));
                &live
            }
        };
        shown.extend(dressing.iter().copied().filter(|decoration| {
            let [x, y] = decoration.position.map(|value| value.floor() as i32);
            visible.contains(aoe_core::TileCoord::new(x, y))
        }));
    }
    shown
}

/// One chunk's dressing, standing on the ground drawn there.
pub(super) fn for_chunk(
    client: &Client,
    chunk: &CachedChunk,
    height: impl Fn([f64; 2]) -> Option<f64>,
) -> Vec<SceneDecoration> {
    let (x, y) = chunk.coordinate();
    let [left, top] = [x * CHUNK_TILES, y * CHUNK_TILES];
    // Dressing is generated without building knowledge; keep it off foundations
    // and finished buildings alike (client-side), with a one-tile margin because
    // plant sprites overhang their tile. Only the buildings at this chunk matter.
    let near: Vec<_> = client
        .village
        .buildings
        .iter()
        .filter(|b| {
            b.bridge_span.is_some()
                || (b.footprint.min.x <= left + CHUNK_TILES
                    && b.footprint.min.y <= top + CHUNK_TILES
                    && b.footprint.max.x >= left
                    && b.footprint.max.y >= top)
        })
        .collect();
    chunk
        .decorations()
        .iter()
        .filter(|decoration| {
            !near
                .iter()
                .any(|building| clears(building, decoration.tile))
        })
        .map(|decoration| {
            let position = [
                f64::from(decoration.tile.x) + 0.5,
                f64::from(decoration.tile.y) + 0.5,
            ];
            sample(
                decoration,
                height(position).unwrap_or_else(|| {
                    elevation_at_tile(client, decoration.tile.x, decoration.tile.y)
                }),
            )
        })
        .collect()
}

/// Whether `building` clears dressing on `tile`: its footprint and the ring of
/// tiles around it (a bridge clears only its own span).
fn clears(building: &aoe_protocol::GameplayBuildingState, tile: aoe_core::TileCoord) -> bool {
    if building.bridge_span.is_some() {
        return building.contains_tile(tile);
    }
    let rect = building.footprint;
    tile.x.saturating_add(1) >= rect.min.x
        && tile.x <= rect.max.x
        && tile.y.saturating_add(1) >= rect.min.y
        && tile.y <= rect.max.y
}

/// Whole scenery sprites standing on their centre tile.
pub(super) fn scenery(scene: &scene::PreparedScene) -> impl Iterator<Item = SceneResource> + '_ {
    scene.decorations.iter().filter_map(|decoration| {
        use aoe_map::DecorationFamily as D;
        let family = D::from_code(decoration.family)?;
        let (kind, visual_family) = match family {
            D::Cliff => (SceneResource::CLIFF, decoration.orientation),
            D::SnowStone => (SceneResource::ROCK, SceneResource::SNOWY),
            D::Stone => (SceneResource::ROCK, decoration.orientation),
            D::Mountain => (SceneResource::MOUNTAIN, decoration.orientation),
            plant => (SceneResource::PLANT, plant as u8),
        };
        let [x, y] = decoration.position.map(|value| value.floor() as u64);
        Some(SceneResource {
            highlight: 0,
            id: (y << 19) | (x << 1) | 1,
            position: decoration.position,
            kind,
            visual_variant: decoration.visual_variant,
            visual_family,
            elevation_meters: decoration.elevation_meters,
        })
    })
}

use super::*;
use aoe_rendering::{GameArt, SceneCamera, resource_sprite_bounds, scene_resource_frame};

/// Resource tiles arrive in the same order on most frames. A new landscape
/// owns a fresh table. Fog or depletion can move a different tile into a slot.
#[derive(Default)]
pub(super) struct ResourceHeights(Vec<(aoe_core::TileCoord, Option<f64>)>);

impl ResourceHeights {
    pub(super) fn resident_bytes(&self) -> usize {
        self.0.capacity() * size_of::<(aoe_core::TileCoord, Option<f64>)>()
    }

    pub(super) fn contact(
        &mut self,
        slot: usize,
        tile: aoe_core::TileCoord,
        scene: &scene::PreparedScene,
    ) -> Option<f64> {
        if let Some(&(cached, height)) = self.0.get(slot)
            && cached == tile
        {
            return height;
        }
        let height = scene.height([f64::from(tile.x) + 0.5, f64::from(tile.y) + 0.5]);
        if let Some(entry) = self.0.get_mut(slot) {
            *entry = (tile, height);
        } else if slot == self.0.len() && slot < 16_384 {
            // At most 384 KiB per scene. Overflow still draws every tree.
            self.0.push((tile, height));
        }
        height
    }
}

pub(in super::super) fn scene_resources(client: &Client) -> Vec<SceneResource> {
    scene_resources_for(client, &scene::prepare(client))
}

pub(in super::super) fn scene_resources_for(
    client: &Client,
    scene: &scene::PreparedScene,
) -> Vec<SceneResource> {
    let visible = resident_visible_tiles(client);
    let now = super::super::now();
    let mut heights = scene.resource_heights.borrow_mut();
    let hovered = client.village.hovered_resource.get();
    let starting: Vec<_> = client.resources.rendered_starting_nodes(now).collect();
    let resources = client
        .terrain_chunks
        .values()
        .filter(|chunk| heights::resident_may_be_visible(client, chunk.coordinate()))
        .flat_map(|chunk| {
            let mesh = scene.mesh(chunk.coordinate());
            chunk
                .resources()
                .enumerate()
                .map(move |(index, (node, family))| {
                    let height = mesh.and_then(|mesh| *mesh.resources.get(index)?);
                    (node, family, height)
                })
        })
        .chain(
            starting
                .iter()
                .map(|node| (node, node.starting_visual_family() as u8, None)),
        )
        .filter(|(resource, _, _)| {
            visible.contains(resource.tile)
                && client.fog.state([resource.tile.x, resource.tile.y]) > 0
        })
        .filter_map(|(resource, family, height)| {
            Some((
                resource,
                family,
                height,
                scene_kind(resource, &client.resources, now)?,
            ))
        })
        .enumerate()
        .map(
            |(slot, (resource, visual_family, height, kind))| SceneResource {
                highlight: if hovered == Some(resource.id) && client.resources.visible(resource.id)
                {
                    client.hover_mode
                } else {
                    0
                },
                id: resource.id,
                position: [
                    f64::from(resource.tile.x) + 0.5,
                    f64::from(resource.tile.y) + 0.5,
                ],
                kind,
                visual_variant: resource.visual_variant,
                visual_family,
                elevation_meters: height
                    .or_else(|| heights.contact(slot, resource.tile, scene))
                    .unwrap_or_else(|| elevation_at_tile(client, resource.tile.x, resource.tile.y)),
            },
        );
    let camera = SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    select_visible_resources(
        resources
            .chain(
                decorations::scenery(scene)
                    .filter(|r| client.fog.state(r.position.map(|v| v.floor() as i32)) > 0),
            )
            // An owner's order is visible even when its destination is unexplored.
            .chain(super::super::village::rally::marker(client)),
        &client.art,
        camera,
    )
}

pub(super) fn select_visible_resources(
    resources: impl IntoIterator<Item = SceneResource>,
    art: &GameArt,
    camera: SceneCamera,
) -> Vec<SceneResource> {
    // Decoded residency already bounds the input (512 chunks / 128 MiB).
    // Do not turn a rendering budget into missing forest: only offscreen or
    // unavailable art is culled. GPU uploads retain their existing byte bound.
    resources
        .into_iter()
        .filter(|resource| {
            let Some(frame) = scene_resource_frame(art, *resource) else {
                return false;
            };
            resource_sprite_bounds(*resource, frame, camera)
                .is_some_and(|bounds| bounds.into_iter().all(f64::is_finite))
        })
        .collect()
}

/// Both natural and starting-kit nodes use the same authoritative stage rule.
pub(super) fn scene_kind(
    node: &ResourceNode,
    cache: &crate::resource_state::ResourceStateCache,
    now_ms: f64,
) -> Option<u8> {
    use crate::resource_state::TreeStage;
    if node.kind != aoe_map::ResourceKind::Wood {
        return cache.visible(node.id).then_some(node.kind as u8);
    }
    match cache.tree_stage(node.id, node.initial_amount, now_ms) {
        TreeStage::Full => Some(1),
        TreeStage::Chopped => Some(SceneResource::CHOPPED_TREE),
        TreeStage::Stump => Some(SceneResource::TREE_STUMP),
        TreeStage::Hidden => None,
    }
}

//! Schedule world-space terrain meshes for the current and approaching view.
use super::super::eviction::sort_chunks;
use super::*;
use aoe_core::TileCoord;
use aoe_rendering::{GroundPatch, chunk_surface_halo, chunk_surface_triangles};

type Coordinate = (i32, i32);

// Limit preparation work, independent of the number of tiles we display.
const PREPARATION_MS: f64 = 6.0;
const MAX_PREPARATIONS: usize = 4;
const RETAINED_BYTES: usize = 20 * 1024 * 1024;
// Wait for the wheel to settle before upgrading drawable meshes.
const ZOOM_SETTLE_MS: f64 = 200.0;

#[derive(Default)]
pub(in super::super::super) struct PatchCache {
    size: i32,
    radius: i32,
    zoomed_at: Option<f64>,
    patches: ChunkTable<Patch>,
}

struct Patch {
    mesh: Rc<GroundMesh>,
    foundations: Option<[[f64; 2]; 2]>,
    dirty: bool,
    /// Plants and rocks clear of the buildings known now. A building change
    /// empties it at once, although the ground itself waits for the camera.
    dressing: std::cell::OnceCell<Vec<SceneDecoration>>,
}

impl std::ops::Deref for Patch {
    type Target = GroundMesh;

    fn deref(&self) -> &GroundMesh {
        &self.mesh
    }
}

/// One chunk of ground in world coordinates, with everything that stands on it
/// and never moves. Built once; every camera position shares it.
pub(crate) struct GroundMesh {
    size: i32,
    tiles: Rc<GroundPatch>,
    faces: Vec<ProjectedSurfaceTriangle>,
    contacts: Contacts,
    /// Ground height under each of the chunk's resources, in the chunk's order.
    pub(in super::super) resources: Vec<Option<f64>>,
}

impl GroundMesh {
    pub(super) fn height(&self, world: [f64; 2]) -> Option<f64> {
        self.contacts.height(&self.faces, world)
    }
}

impl Patch {
    fn build(client: &Client, key: Coordinate, size: i32, refined: bool) -> Self {
        let origin = [key.0 * CHUNK_TILES, key.1 * CHUNK_TILES];
        let region = TileRect::from_xywh(origin[0], origin[1], CHUNK_TILES, CHUNK_TILES);
        let halo = chunk_surface_halo(size, refined);
        let support = TileRect::from_xywh(
            origin[0] - halo,
            origin[1] - halo,
            CHUNK_TILES + 2 * halo,
            CHUNK_TILES + 2 * halo,
        );
        let first = [support.min.x, support.min.y].map(|n| n.div_euclid(CHUNK_TILES));
        let last = [support.max.x - 1, support.max.y - 1].map(|n| n.div_euclid(CHUNK_TILES));
        #[cfg(feature = "frame-bench")]
        let samples = super::super::super::perf::Scope::new(30);
        let mut tiles = Vec::with_capacity((support.width() * support.height()) as usize);
        for y in first[1]..=last[1] {
            for x in first[0]..=last[0] {
                if let Some(chunk) = client.terrain_chunks.get(&(x, y)) {
                    for (at, tile, appearance) in chunk.scene_tiles() {
                        if support.contains(at) {
                            tiles.push(terrain_scene_sample(at, tile, appearance));
                        }
                    }
                }
            }
        }
        #[cfg(feature = "frame-bench")]
        drop(samples);
        #[cfg(feature = "frame-bench")]
        let foundation_stage = super::super::super::perf::Scope::new(31);
        let foundation_view = foundations::view_bounds(&tiles, &client.art);
        paint_foundations(client, &mut tiles, foundation_view);
        #[cfg(feature = "frame-bench")]
        drop(foundation_stage);
        #[cfg(feature = "frame-bench")]
        let mesh = super::super::super::perf::Scope::new(32);
        let faces = chunk_surface_triangles(&tiles, region, size, refined);
        #[cfg(feature = "frame-bench")]
        drop(mesh);
        tiles.retain(|tile| {
            region.contains(TileCoord::new(
                tile.position[0] as i32,
                tile.position[1] as i32,
            ))
        });
        tiles.shrink_to_fit();
        let contacts = Contacts::new(&faces);
        let mut mesh = GroundMesh {
            size,
            tiles: Rc::new(GroundPatch::new(tiles)),
            faces,
            contacts,
            resources: Vec::new(),
        };
        if let Some(chunk) = client.terrain_chunks.get(&key) {
            mesh.resources = chunk
                .resources()
                .map(|(node, _)| {
                    mesh.height([f64::from(node.tile.x) + 0.5, f64::from(node.tile.y) + 0.5])
                })
                .collect();
        }
        Self {
            mesh: Rc::new(mesh),
            foundations: foundation_view,
            dirty: !refined,
            dressing: Default::default(),
        }
    }

    fn bytes(&self) -> usize {
        self.tiles.resident_bytes()
            + self.faces.capacity() * size_of::<ProjectedSurfaceTriangle>()
            + self.contacts.resident_bytes()
            + self.dressing.get().map_or(0, Vec::capacity) * size_of::<SceneDecoration>()
            + self.resources.capacity() * size_of::<Option<f64>>()
    }
}

impl PatchCache {
    pub(super) fn advance(&mut self, client: &Client, ahead: Camera) -> bool {
        let size = cell_size(client.camera);
        if self.size != size {
            if self.size != 0 {
                self.zoomed_at = Some(super::super::super::now());
            }
            self.size = size;
            self.radius = self.radius.max(radius(size));
        }
        let zooming = self
            .zoomed_at
            .is_some_and(|at| super::super::super::now() - at < ZOOM_SETTLE_MS);
        let moving = zooming || ahead.center != client.camera.center;
        let mut jobs = Vec::new();
        for &key in client.terrain_chunks.keys() {
            let patch = self.patches.get(&key);
            // A mesh is in world coordinates and remains drawable at any zoom.
            // Keep one mesh per chunk and replace it only when its job completes.
            if patch.is_some_and(|p| moving || (p.size == size && !p.dirty)) {
                continue;
            }
            let visible = heights::patch_may_intersect(client, client.camera, key);
            let camera = if visible {
                client.camera
            } else if heights::patch_may_intersect(client, ahead, key) {
                ahead
            } else {
                continue;
            };
            // Finish base coverage before spending a turn on refinements.
            let priority = (patch.is_some(), !visible);
            jobs.push((priority, chunk_distance_for(key, camera), key));
        }
        sort_chunks(&mut jobs);
        let started = super::super::super::now();
        let mut visible_updated = false;
        for (index, ((refined, prefetch), _, key)) in
            jobs.into_iter().take(MAX_PREPARATIONS).enumerate()
        {
            if index > 0 && super::super::super::now() - started >= PREPARATION_MS {
                break;
            }
            self.patches
                .insert(key, Patch::build(client, key, size, refined));
            visible_updated |= !prefetch;
        }
        self.evict(client, ahead);
        visible_updated
    }

    fn evict(&mut self, client: &Client, ahead: Camera) {
        let bytes = self.resident_bytes();
        if bytes <= RETAINED_BYTES {
            return;
        }
        let mut bytes = bytes;
        let mut distant = self
            .patches
            .keys()
            .copied()
            .filter(|&key| !heights::patch_may_intersect(client, client.camera, key))
            .map(|key| ((false, false), chunk_distance_for(key, ahead), key))
            .collect::<Vec<_>>();
        sort_chunks(&mut distant);
        for (_, _, key) in distant.into_iter().rev() {
            if bytes <= RETAINED_BYTES {
                break;
            }
            if let Some(patch) = self.patches.remove(&key) {
                bytes -= patch.bytes();
            }
        }
    }

    pub(in super::super) fn chunk_arrived(&mut self, key: Coordinate) {
        let halo = self.radius;
        for y in key.1 - halo..=key.1 + halo {
            for x in key.0 - halo..=key.0 + halo {
                if let Some(patch) = self.patches.get_mut(&(x, y)) {
                    patch.dirty = true;
                }
            }
        }
    }

    pub(in super::super) fn source_evicted(&mut self, chunks: &ChunkTable<CachedChunk>) {
        let retired: Vec<_> = self
            .patches
            .keys()
            .copied()
            .filter(|key| !chunks.contains_key(key))
            .collect();
        for key in retired {
            self.patches.remove(&key);
            self.chunk_arrived(key);
        }
    }

    pub(super) fn foundations_changed(&mut self, key: FoundationKey) {
        for patch in self.patches.values_mut() {
            if foundations::in_view(&key, patch.foundations) {
                patch.dirty = true;
                patch.dressing.take();
            }
        }
    }

    /// The dressing of a chunk that has a mesh, worked out once per building
    /// change near it.
    pub(in super::super) fn dressing(
        &self,
        client: &Client,
        chunk: &CachedChunk,
    ) -> Option<&[SceneDecoration]> {
        let patch = self.patches.get(&chunk.coordinate())?;
        Some(
            patch
                .dressing
                .get_or_init(|| decorations::for_chunk(client, chunk, |world| patch.height(world))),
        )
    }

    pub(in super::super::super) fn resident_bytes(&self) -> usize {
        self.patches.values().map(Patch::bytes).sum()
    }

    pub(super) fn scene(&self, client: &Client) -> Option<PreparedScene> {
        let patches = client
            .terrain_chunks
            .keys()
            .filter(|&&key| heights::patch_may_intersect(client, client.camera, key))
            .map(|key| Some((*key, self.patches.get(key)?.mesh.clone())))
            .collect::<Option<Vec<_>>>()?;
        let mut faces = Vec::new();
        for (_, mesh) in &patches {
            faces.extend(mesh.faces.iter().filter_map(|face| {
                let mut face = *face;
                face.project_to(client.camera);
                face.intersects_viewport(client.camera.viewport)
                    .then_some(face)
            }));
        }
        let mut scene =
            PreparedScene::from_triangles(client.camera, Vec::new(), faces, Contacts::default());
        scene.ground = patches.iter().map(|(_, m)| m.tiles.clone()).collect();
        scene.ground_range = patches.iter().fold([0.0; 2], |r: [f64; 2], (_, m)| {
            [r[0].min(m.contacts.range[0]), r[1].max(m.contacts.range[1])]
        });
        scene.meshes = patches;
        Some(scene)
    }
}

fn radius(size: i32) -> i32 {
    if size == 0 {
        return 0;
    }
    chunk_surface_halo(size, true)
        .unsigned_abs()
        .div_ceil(CHUNK_TILES as u32) as i32
}

fn cell_size(camera: Camera) -> i32 {
    let projected_tile_area = aoe_core::ISO_TILE_WIDTH * aoe_core::ISO_TILE_HEIGHT * 0.5;
    let world_area =
        camera.viewport[0] * camera.viewport[1] / (projected_tile_area * camera.zoom * camera.zoom);
    let mut step = 1;
    // Size depends on zoom and backing only. World-aligned patch boundaries
    // and tessellation do not change under camera translation.
    while f64::from(step * step) * 4_096.0 < world_area && step < CHUNK_TILES {
        step *= 2;
    }
    step
}

#[path = "patches/tests.rs"]
#[cfg(test)]
mod tests;

//! Local AoE II atlas rendering through the shared WebGPU sprite pipeline.
use crate::{Counters, Renderer, web::Sprite};

mod atlas;
pub(crate) mod pick_alpha;
pub use atlas::{
    AtlasAddress, GAME_ATLAS_BYTES, GAME_ATLAS_PAGE_BYTES, GAME_ATLAS_PAGES, GAME_ATLAS_SIDE,
    MAX_GAME_ATLAS_PAGES, TerrainTopology, atlas_mask_page, atlas_pages,
};
pub use pick_alpha::PickMasks;

const TREE_VISUAL_VARIANTS: [u8; 40] = [
    0, 1, 2, 4, 6, 7, 9, 10, 11, 12, 13, 0, 1, 2, 4, 6, 7, 9, 10, 11, 12, 13, 0, 1, 2, 4, 6, 7, 9,
    10, 11, 12, 13, 0, 1, 2, 4, 3, 5, 8,
];

/// Selects the reviewed resource frame shared by rendering and viewport culling.
pub fn resource_frame_index(kind: u8, variant: u8, frame_count: usize) -> Option<usize> {
    if frame_count == 0 {
        return None;
    }
    Some(if kind == 1 && frame_count >= 14 {
        usize::from(TREE_VISUAL_VARIANTS[usize::from(variant) % TREE_VISUAL_VARIANTS.len()])
    } else {
        usize::from(variant) % frame_count
    })
}

#[derive(Clone, Copy)]
pub struct GameFrame {
    /// Zero for static PNG art; otherwise one plus its native residency index.
    pub stream: u32,
    pub atlas: AtlasAddress,
    pub size: [f32; 2],
    pub anchor: [f32; 2],
}

/// Optional nonblocking scenery; an empty group means the pack has no such art.
#[derive(Default)]
pub struct SceneryArt {
    /// Native bare furrows under a Farm that is still being seeded.
    pub farm_seedbed: (Vec<GameFrame>, Option<TerrainTopology>),
    /// Native DAT gather-point flag (ten cells).
    pub rally_flags: Vec<GameFrame>,
    /// Raw 25-slot cliff-face group; only the reviewed slots are drawn.
    pub cliff_faces: Vec<GameFrame>,
    /// Grey rock piles drawn as loose rocks.
    pub rocks: Vec<GameFrame>,
    /// Native scrub prefix; only the three low succulent forms are selected.
    pub shrubs: Vec<GameFrame>,
    pub snags: Vec<GameFrame>,
    pub stumps: Vec<GameFrame>,
    /// Fallen mossy wood.
    pub logs: Vec<GameFrame>,
}

/// The art of trees, plants, rocks and cliffs.
pub type NatureArt = crate::nature_art::ByUnitId<BuildingArt>;

pub struct GameArt {
    /// Native geometry remains immutable while these physical addresses change.
    pub resident: Vec<Option<AtlasAddress>>,
    /// Packed per-frame alpha masks for pixel-accurate picking; empty
    /// rectangles keep the rectangle hit (see `pick_alpha`).
    pub pick_masks: PickMasks,
    /// Native stream cells whose aligned mask contains an authored shadow.
    pub resident_shadows: Vec<u32>,
    /// Milliseconds since destruction in ID order. Populate via set_building_clocks.
    pub building_clocks: Vec<(u32, f64)>,
    pub actors: Vec<Vec<GameFrame>>,
    /// Native DAT direction count for each semantic actor pose.
    pub actor_rows: Vec<usize>,
    /// Semantic building slots, including the current age-specific identities.
    pub buildings: [Vec<GameFrame>; 88],
    /// Shore fish and naval working art.
    pub fishing: [Vec<GameFrame>; 12],
    pub village: [Vec<GameFrame>; 9],
    pub compositions: Vec<BuildingArt>,
    /// DAT resource and scenery recipes use the same part and lifecycle format.
    pub environment: NatureArt,
    /// Additional DAT foundation sheet, resolved from its terrain directory.
    pub foundation: (Vec<GameFrame>, Option<TerrainTopology>),
    pub walking: Vec<GameFrame>,
    pub standing: Vec<GameFrame>,
    pub grass: Vec<GameFrame>,
    /// Local terrain groups in this order: temperate grass, dry grass, dirt,
    /// sand, native rock, water, optional forest
    /// accents, then the optional ground-variety sheets: grass and dirt mix,
    /// worn grass, lush grass, gravel and native snow. Mud and absent ice reuse
    /// dirt/water detail.
    /// Map binding stays in the client so the renderer remains independent
    /// from geographic map contracts.
    pub terrain: [Vec<GameFrame>; 16],
    /// Authored sheet topology; never infer a repeating sheet from frame count.
    pub terrain_topology: [Option<TerrainTopology>; 16],
    /// Optional water depth sheets beside `terrain[5]`, the light shallow
    /// sheet: medium water, deep water, frozen water (ice), wadeable marsh and,
    /// last, the dirt road ground (scene material 18, not water at all).
    /// Empty depth sheets draw shallow water; absent ice uses water detail.
    pub water_depth: [(Vec<GameFrame>, Option<TerrainTopology>); 5],
    /// Resource groups in map wire order: food, wood, gold, then stone.
    /// Empty groups deliberately mean that no reviewed real-pack art exists.
    pub resources: [Vec<GameFrame>; 4],
    /// Frame-for-frame shadow masks paired with the broadleaf tree group.
    pub tree_shadows: Vec<GameFrame>,
    /// Optional raw conifer and palm prefixes; empty alone means unavailable.
    pub tree_families: [Vec<GameFrame>; 2],
    pub scenery: SceneryArt,
}

impl GameArt {
    /// Keep the first presentation for a repeated ID, as in the rubble list.
    pub fn set_building_clocks(&mut self, clocks: impl Iterator<Item = (u32, f64)>) {
        self.building_clocks.clear();
        self.building_clocks.extend(clocks);
        aoe_core::sort_by_u64(&mut self.building_clocks, |&(id, _)| u64::from(id));
    }

    /// Culling, native demand and drawing all use the same destruction time.
    pub fn building_elapsed(&self, id: u32) -> f64 {
        let index = self.building_clocks.partition_point(|&(key, _)| key < id);
        self.building_clocks
            .get(index)
            .filter(|&&(key, _)| key == id)
            .map_or(0.0, |&(_, millis)| millis)
    }

    /// One conservative bound for all phases, headings and resident
    /// fallbacks in each animation row. Include markers and selection
    /// rings even for art that hasn't streamed in yet.
    pub fn pose_extents(&self) -> Vec<[f64; 2]> {
        let scale =
            aoe_core::ISO_TILE_WIDTH / f64::from(crate::terrain::TERRAIN_NATIVE_DIAMOND_WIDTH);
        self.actors
            .iter()
            .map(|frames| {
                let mut extent = [64.0; 2];
                for frame in frames {
                    crate::sprite_extents::include(
                        &mut extent,
                        frame.size,
                        frame.anchor,
                        [0.0; 2],
                        scale,
                    );
                }
                extent
            })
            .collect()
    }

    /// Conservative world-pixel reaches for actors and buildings. Compute once
    /// per prepared scene: native geometry is immutable during atlas streaming.
    pub fn scene_actor_extents(&self) -> [[f64; 2]; 2] {
        // Covers diagnostic markers and selection rings even without native art.
        let mut extents = [[512.0; 2]; 2];
        let scale =
            aoe_core::ISO_TILE_WIDTH / f64::from(crate::terrain::TERRAIN_NATIVE_DIAMOND_WIDTH);
        for frame in self.actors.iter().flatten() {
            crate::sprite_extents::include(
                &mut extents[0],
                frame.size,
                frame.anchor,
                [0.0; 2],
                scale,
            );
        }
        let mut include = |frame: GameFrame, offset| {
            crate::sprite_extents::include(
                &mut extents[1],
                frame.size,
                frame.anchor,
                offset,
                scale,
            );
        };
        for &frame in self.buildings.iter().flatten() {
            include(frame, [0.0; 2]);
        }
        for building in &self.compositions {
            for part in building
                .parts
                .iter()
                .chain(&building.construction)
                .chain(building.states.iter().flat_map(|(_, parts)| parts))
                .chain(building.damage.iter().flat_map(|damage| &damage.parts))
            {
                include(part.frame, part.offset);
                for &frame in &part.animation {
                    include(frame, part.offset);
                }
            }
        }
        extents
    }
}

/// A DAT recipe resolved into the shared runtime atlas. Offsets are native
/// source pixels, with the annex's tile displacement projected once at load.
#[derive(Clone)]
pub struct BuildingPart {
    pub frame: GameFrame,
    pub animation: Vec<GameFrame>,
    pub angles: u16,
    pub frame_rate: f32,
    pub replay_delay: f32,
    pub offset: [f32; 2],
    pub depth: f32,
}

pub struct BuildingDamage {
    pub damage_percent: u8,
    pub apply_mode: u8,
    pub parts: Vec<BuildingPart>,
}

pub struct BuildingArt {
    pub unit_id: i32,
    pub footprint: [f32; 2],
    pub foundation_material: Option<u8>,
    pub parts: Vec<BuildingPart>,
    pub construction: Vec<BuildingPart>,
    pub states: Vec<(u8, Vec<BuildingPart>)>,
    pub damage: Vec<BuildingDamage>,
}

impl BuildingArt {
    pub fn destruction_millis(&self) -> u32 {
        self.states
            .iter()
            .filter(|(role, _)| *role == 0)
            .flat_map(|(_, p)| p)
            .map(|p| {
                ((p.animation.len().max(1) / usize::from(p.angles).max(1)) as f64
                    * f64::from(p.frame_rate)
                    * 1000.0)
                    .ceil() as u32
            })
            .max()
            .unwrap_or(0)
    }

    pub fn damage_stage(&self, hp: u16, max_hp: u16) -> u8 {
        if max_hp == 0 {
            return 0;
        }
        self.damage
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                u32::from(max_hp.saturating_sub(hp)) * 100
                    >= u32::from(max_hp) * u32::from(d.damage_percent)
            })
            .max_by_key(|(_, d)| d.damage_percent)
            .map_or(0, |(i, _)| (i + 1) as u8)
    }
}

impl Renderer {
    pub fn upload_game_atlas(&mut self, pixels: &[u8]) -> Result<(), String> {
        let Some(pages) = atlas_pages(pixels.len()) else {
            return Err("Invalid game atlas size".into());
        };
        let texture = self.create_game_atlas(pages)?;
        for (layer, page) in (0..).zip(pixels.chunks_exact(GAME_ATLAS_PAGE_BYTES)) {
            self.write_game_atlas_page(&texture, layer, page);
        }
        self.install_game_atlas(texture);
        Ok(())
    }

    /// Allocates the zeroed five-page atlas texture without installing it.
    pub(crate) fn create_game_atlas(&self, pages: u32) -> Result<wgpu::Texture, String> {
        let limits = self.device.limits();
        if limits.max_texture_dimension_2d < GAME_ATLAS_SIDE
            || limits.max_texture_array_layers < pages
        {
            return Err("WebGPU cannot support the bounded five-page atlas".into());
        }
        Ok(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("local AoE II game atlas"),
            size: wgpu::Extent3d {
                width: GAME_ATLAS_SIDE,
                height: GAME_ATLAS_SIDE,
                depth_or_array_layers: pages,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }))
    }

    /// One layer per write bounds browser/GPU staging to one page, and only
    /// its occupied rows are staged: the texture starts zeroed.
    pub(crate) fn write_game_atlas_page(&self, texture: &wgpu::Texture, layer: u32, page: &[u8]) {
        let side = GAME_ATLAS_SIDE;
        let rows = atlas::occupied_rows(page);
        if rows == 0 {
            return;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                ..texture.as_image_copy()
            },
            &page[..rows as usize * side as usize * 4],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 4),
                rows_per_image: Some(side),
            },
            wgpu::Extent3d {
                width: side,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
    }

    pub(crate) fn install_game_atlas(&mut self, texture: wgpu::Texture) {
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        self.instances.rebind_resources(
            &self.device,
            &self.pipeline.get_bind_group_layout(0),
            &view,
            &sampler,
        );
        self._atlas.destroy();
        self._atlas = texture;
    }

    pub fn render_game(
        &mut self,
        art: &GameArt,
        unit: [f32; 2],
        target: [f32; 2],
        moving: bool,
        animation: usize,
        facing: (usize, bool),
    ) -> Result<Counters, String> {
        let sprites = game_sprites(art, unit, target, moving, animation, facing);
        self.render_sprites(&sprites)
    }
}

pub(crate) fn game_sprites(
    art: &GameArt,
    unit: [f32; 2],
    target: [f32; 2],
    moving: bool,
    animation: usize,
    facing: (usize, bool),
) -> Vec<Sprite> {
    let mut sprites = Vec::new();
    for row in -1_i32..28 {
        for column in -1_i32..11 {
            let frame =
                art.grass[(row * 7 + column * 13).unsigned_abs() as usize % art.grass.len()];
            push(
                &mut sprites,
                frame,
                [
                    column as f32 * 96.0 + (row % 2) as f32 * 48.0,
                    row as f32 * 24.0,
                ],
                1.0,
                false,
            );
        }
    }
    if moving {
        ring(&mut sprites, target, [0.95, 0.79, 0.3, 1.0], 12.0);
    }
    ring(&mut sprites, unit, [0.85, 0.95, 0.65, 1.0], 22.0);
    let frames = if moving { &art.walking } else { &art.standing };
    let frame = frames[facing.0 * 10 + if moving { animation % 10 } else { 0 }];
    push(&mut sprites, frame, unit, 1.35, facing.1);
    sprites
}

fn push(
    sprites: &mut Vec<Sprite>,
    frame: GameFrame,
    position: [f32; 2],
    scale: f32,
    flipped: bool,
) {
    let [w, h] = frame.size.map(|n| n * scale);
    let [ax, ay] = frame.anchor.map(|n| n * scale);
    let x = position[0] - if flipped { w - ax } else { ax };
    let y = position[1] - ay;
    let mut uv = frame.atlas.uv;
    if flipped {
        uv[0] += uv[2];
        uv[2] = -uv[2];
    }
    sprites.push(Sprite {
        position: [(x + w / 2.0) / 480.0 - 1.0, 1.0 - (y + h / 2.0) / 320.0],
        radius: [w / 960.0, h / 640.0],
        color: [1.0; 4],
        uv,
        depths: [0.0; 4],
        terrain_blend: [[0.0; 4]; 2],
        pages: [frame.atlas.page, 0, 0, 0],
    });
}

fn ring(sprites: &mut Vec<Sprite>, p: [f32; 2], color: [f32; 4], radius: f32) {
    for [cos, sin] in RING_POINTS {
        let x = p[0] + cos * radius;
        let y = p[1] + sin * radius * 0.45;
        sprites.push(Sprite {
            position: [x / 480.0 - 1.0, 1.0 - y / 320.0],
            radius: [1.2 / 480.0, 1.2 / 320.0],
            color,
            uv: [
                0.0,
                0.0,
                1.0 / GAME_ATLAS_SIDE as f32,
                1.0 / GAME_ATLAS_SIDE as f32,
            ],
            depths: [0.0; 4],
            terrain_blend: [[0.0; 4]; 2],
            pages: [AtlasAddress::WHITE.page, 0, 0, 0],
        });
    }
}

// Pinned Rust 1.93.1 wasm32 sin/cos at the fixed ring angles.
const RING_POINTS: [[f32; 2]; 48] = [
    [1.0, 0.0],
    [0.9914448857307434, 0.13052619993686676],
    [0.9659258127212524, 0.258819043636322],
    [0.9238795042037964, 0.3826834559440613],
    [0.8660253882408142, 0.5],
    [0.7933533191680908, 0.6087614893913269],
    [0.7071067690849304, 0.7071067690849304],
    [0.6087613701820374, 0.7933533787727356],
    [0.4999999701976776, 0.866025447845459],
    [0.3826834261417389, 0.9238795042037964],
    [0.25881895422935486, 0.9659258723258972],
    [0.1305261254310608, 0.9914448857307434],
    [-4.371138828673793e-8, 1.0],
    [-0.13052621483802795, 0.9914448857307434],
    [-0.2588191628456116, 0.9659258127212524],
    [-0.3826833963394165, 0.9238795638084412],
    [-0.5000000596046448, 0.8660253882408142],
    [-0.6087614297866821, 0.7933533191680908],
    [-0.7071067690849304, 0.7071067690849304],
    [-0.7933533191680908, 0.6087614297866821],
    [-0.8660255074501038, 0.4999998211860657],
    [-0.9238796234130859, 0.38268327713012695],
    [-0.9659258723258972, 0.25881892442703247],
    [-0.9914448261260986, 0.1305263191461563],
    [-1.0, -8.742277657347586e-8],
    [-0.9914448261260986, -0.13052625954151154],
    [-0.9659258127212524, -0.2588190734386444],
    [-0.9238794445991516, -0.382683664560318],
    [-0.8660252690315247, -0.5000001788139343],
    [-0.7933533787727356, -0.6087613701820374],
    [-0.7071068286895752, -0.7071067094802856],
    [-0.6087614893913269, -0.793353259563446],
    [-0.49999991059303284, -0.866025447845459],
    [-0.382683128118515, -0.9238796830177307],
    [-0.25881898403167725, -0.9659258723258972],
    [-0.13052591681480408, -0.9914448857307434],
    [1.1924880638503055e-8, -1.0],
    [0.13052640855312347, -0.9914448261260986],
    [0.25881901383399963, -0.9659258127212524],
    [0.3826836049556732, -0.9238794445991516],
    [0.5000003576278687, -0.8660252094268799],
    [0.6087615489959717, -0.793353259563446],
    [0.7071070075035095, -0.7071065306663513],
    [0.7933533787727356, -0.6087613701820374],
    [0.8660255670547485, -0.4999997615814209],
    [0.9238795638084412, -0.3826834261417389],
    [0.9659257531166077, -0.2588192820549011],
    [0.9914449453353882, -0.13052575290203094],
];

#[cfg(test)]
mod tests;

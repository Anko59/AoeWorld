use super::*;

/// Only request vertices of the bounded displayed mesh. Never duplicate the
/// entire resident chunk set in a second art/material cache.
pub(super) fn assign_materials(
    triangles: &mut [ProjectedSurfaceTriangle],
    terrain: &[SceneTerrain],
) {
    // Land and water own separate vertex materials: water classes blend with
    // each other and land materials with each other, never across the shore.
    for wet in [false, true] {
        let mut keys = crate::WorldKeyIndex::default();
        let mut materials = Vec::new();
        for triangle in triangles.iter().filter(|triangle| blendable(triangle, wet)) {
            for point in triangle.points {
                let index = keys.entry(material_tile(point));
                if index == materials.len() {
                    materials.push((triangle.material, None));
                } else {
                    let value: &mut (u8, Option<u8>) = &mut materials[index];
                    value.0 = fallback(value.0, triangle.material);
                }
            }
        }
        debug_assert!(materials.len() <= MAX_SURFACE_TRIANGLES * 3);
        for sample in terrain {
            if sample.material != ROAD
                && water_material(sample.material) == wet
                && (wet || sample.surface.water == 0)
                && sample.surface.kind != SceneTerrainSurface::CLIFF
            {
                if let Some(index) = keys.get(tile_key(sample.position)) {
                    materials[index].1 = Some(sample.material);
                }
            }
        }
        for triangle in triangles.iter_mut() {
            if blendable(triangle, wet) {
                let mut vertex_materials = [triangle.material; 3];
                for index in 0..3 {
                    let point = triangle.points[index];
                    if let Some(slot) = keys.get(material_tile(point)) {
                        let (fallback, source) = materials[slot];
                        vertex_materials[index] = source.unwrap_or(fallback);
                    }
                }
                triangle.texture_materials = Some(vertex_materials);
            }
        }
    }
}

/// Scene material of the native farm field, painted by the building foundations.
pub(crate) const FARM_FIELD: u8 = 17;
pub(crate) const UNSEEDED_FARM_FIELD: u8 = 19;
/// First of the four regional DE grounds (scene 20 to 23).
pub(crate) const REGIONAL_GROUND: u8 = 20;

pub(super) const ROAD: u8 = 18;
const WORN: u8 = 24;

/// The age at the last sighting, including in remembered territory.
pub(crate) fn road_sheet(pattern: u16) -> u8 {
    match pattern >> 9 {
        1 => 2,
        2 => WORN,
        _ => ROAD,
    }
}

pub(super) fn has_footprint(material: u8) -> bool {
    material == ROAD || is_farm_field(material)
}

pub(super) fn is_farm_field(material: u8) -> bool {
    matches!(material, FARM_FIELD | UNSEEDED_FARM_FIELD)
}

fn blendable(triangle: &ProjectedSurfaceTriangle, wet: bool) -> bool {
    // A farm field is one material to its very edge. Its vertices read the
    // tile half a tile behind each corner, so blending would turn the far
    // corner of an isolated field into the dirt around it. Road edges have their own
    // tile-space coverage and must never leak into a neighbouring blend.
    !has_footprint(triangle.material)
        && !triangle.skirt()
        && triangle.texture_materials.is_some()
        && water_material(triangle.material) == wet
}

/// Scene materials drawn with water art: medium 5, shallow 10, deep 11 and
/// ford shallows 12.
pub(crate) fn water_material(material: u8) -> bool {
    matches!(material, 5 | 10..=12)
}

/// Material of a vertex whose owning tile is not displayed or is across the
/// shore: the lowest land code, or the shallowest water class.
fn fallback(current: u8, candidate: u8) -> u8 {
    let rank = |material| match material {
        10 => 0,
        12 => 1,
        5 => 2,
        11 => 3,
        other => 4 + other,
    };
    if rank(candidate) < rank(current) {
        candidate
    } else {
        current
    }
}

fn material_tile(point: SurfacePoint) -> [i32; 2] {
    // Anchor material at source tile centres, with a single world-keyed owner
    // for shared vertices. This removes camera/chunk-order dependent borders.
    [
        (point.world[0] - 0.5).floor() as i32,
        (point.world[1] - 0.5).floor() as i32,
    ]
}

pub(super) fn texture_subdivisions(size: i32, cells: usize) -> i32 {
    let mut divisions = 1_i32;
    while divisions < size
        && cells
            .saturating_mul(8)
            .saturating_mul(divisions as usize)
            .saturating_mul(divisions as usize)
            <= MAX_SURFACE_TRIANGLES
    {
        divisions *= 2;
    }
    divisions
}

type Sheet<'a> = (usize, &'a [GameFrame], Option<crate::TerrainTopology>);

/// During a pan thousands of faces use the same few active mip ranges.
/// Keep the table local to this density choice. A single streamed cliff
/// should not have to resolve every material in the pack.
pub(super) struct Palette<'a> {
    art: &'a GameArt,
    sheets: Option<[Option<Sheet<'a>>; directory::MATERIALS]>,
}

impl<'a> Palette<'a> {
    fn new(art: &'a GameArt, faces: usize) -> Self {
        let sheets = (faces >= directory::MATERIALS)
            .then(|| std::array::from_fn(|m| terrain_group(art, m as u8)));
        Self { art, sheets }
    }

    fn sheet(&self, material: u8) -> Option<Sheet<'a>> {
        if let Some(sheets) = &self.sheets
            && let Some(sheet) = sheets.get(usize::from(material))
        {
            return *sheet;
        }
        terrain_group(self.art, material)
    }

    pub(super) fn bed(&self) -> u8 {
        if self.art.terrain[6].is_empty() { 2 } else { 6 }
    }

    pub(super) fn address(&self, material: u8, tile: [i32; 2]) -> Option<AtlasAddress> {
        self.frame(material, tile).map(|frame| frame.atlas)
    }

    fn frame(&self, material: u8, tile: [i32; 2]) -> Option<GameFrame> {
        let (_, frames, topology) = self.sheet(material)?;
        if let [only] = frames {
            return Some(*only);
        }
        frames
            .get(frame_index(topology, tile, frames.len()))
            .copied()
    }
}

pub(crate) fn apply_terrain_textures(triangles: &mut [ProjectedSurfaceTriangle], art: &GameArt) {
    #[cfg(feature = "frame-bench")]
    crate::frame_cost::add(
        crate::frame_cost::Counter::TexturedTriangles,
        triangles.len(),
    );
    let sheets = Palette::new(art, triangles.len());
    let planar = art
        .terrain_topology
        .iter()
        .any(|t| matches!(t, Some(crate::TerrainTopology::Dds { .. })));
    for triangle in triangles {
        if super::cliff_art::apply(triangle, art) {
            continue;
        }
        if planar || triangle.road() != 0 {
            triangle.texture_mode = (triangle.texture_mode & !7) | directory::TILED;
        }
        // If the bank sheet is only the pack's generic grass placeholder,
        // use neutral rock detail rather than a green vertical beach face.
        if triangle.skirt() && !water_material(triangle.material) {
            let bank = sheets.frame(triangle.material, triangle.texture_tile);
            let grass = sheets.frame(0, triangle.texture_tile);
            if bank
                .zip(grass)
                .is_some_and(|(bank, grass)| bank.atlas == grass.atlas)
            {
                triangle.material = 4;
            }
        }
        // Physical cliff ledges keep surrounding ground. A pack with
        // absent/incomplete face art still needs visible impassable rock.
        if !triangle.pickable() && !triangle.skirt() && !super::cliff_art::available(art) {
            triangle.material = 4;
            triangle.tint = 2;
            triangle.appearance = 0;
            triangle.mix = [0; 6];
            triangle.floor_strengths = None;
            triangle.texture_materials = None;
            triangle.texture_blend = None;
        }
        // Native mountain art already carries its relief. A coarse cell's
        // ramp/cliff marker must not paint a flat polygon over that art.
        let native_top =
            !triangle.skirt() && (triangle.pickable() || super::cliff_art::available(art));
        if native_top
            && matches!(triangle.material, 4 | 7)
            && triangle.mix == [0; 6]
            && triangle.appearance & mix::support::FULL == 0
        {
            triangle.tint = 0;
        }
        triangle.appearance &= !super::landscape::NATIVE_ICE;
        if mix::coast::texture(triangle, &sheets, planar) {
            continue;
        }
        if is_farm_field(triangle.material) && triangle.appearance & 15 == 15 {
            if planar
                && let (Some(crop), Some(dirt)) = (
                    sheets.address(triangle.material, triangle.texture_tile),
                    sheets.address(2, triangle.texture_tile),
                )
            {
                triangle.texture_materials = Some([triangle.material, 2, triangle.material]);
                triangle.texture_uv = Some(crop);
                triangle.texture_blend = Some([dirt, crop]);
                continue;
            }
            triangle.appearance = 0;
        }
        if mix::texture(triangle, &sheets) {
            if !art.water_depth[2].0.is_empty() {
                triangle.appearance |= super::landscape::NATIVE_ICE;
            }
            continue;
        }
        // Rock and snow draw native ground colours on pure and mixed faces.
        // Vertical closures and missing cliff art retain their stone kernel.
        let cliff = triangle.skirt() || (!triangle.pickable() && !super::cliff_art::available(art));
        let procedural = |material: u8| {
            (material == 4 && cliff)
                || material == 9
                || (material == 8 && art.water_depth[2].0.is_empty())
        };
        if procedural(triangle.material) {
            triangle.texture_materials = None;
            let ramp = triangle.tint == 1 || matches!(triangle.tint, 21..=26);
            triangle.tint = match triangle.material {
                7 => 6,
                8 => 8,
                9 => 9,
                _ if triangle.skirt() || matches!(triangle.tint, 7 | 23) => 7,
                _ if matches!(triangle.tint, 2 | 12) => 12,
                _ => 5,
            };
            if ramp {
                // Reserve base+16 codes without changing the surface packet ABI.
                triangle.tint += 16;
            }
        }
        if triangle
            .texture_materials
            .is_some_and(|materials| materials.into_iter().any(procedural))
        {
            triangle.texture_materials = None;
        }
        // A face over several tiles samples each tile's own frame, so its layers
        // differ whenever their sheets do, whatever the origin tile happens to show.
        let tiled = triangle.mode() == directory::TILED;
        let distinct = |first: u8, second: u8, a: &AtlasAddress, b: &AtlasAddress| {
            if tiled {
                sheets.sheet(first).map(|group| group.0)
                    != sheets.sheet(second).map(|group| group.0)
            } else {
                a != b
            }
        };
        if triangle.appearance & 1 != 0
            && matches!(triangle.material, 0 | 1 | 2 | 6)
            && triangle.tint <= 3
            && !triangle.skirt()
        {
            let palette = (triangle.appearance >> 1) & 7;
            let dry = triangle.material == 1 || matches!(palette, 3 | 4);
            // Ecological palettes must not replace authoritative dirt with grass.
            let primary = if triangle.material == 2 {
                2
            } else if dry {
                1
            } else {
                0
            };
            let a = sheets.address(primary, triangle.texture_tile);
            // Restore reviewed native leaf litter, retaining its coordinate-stable
            // accent selection, not claiming periodic seams. Packs without optional
            // forest art fall back to a dirt bed.
            let bed = sheets.bed();
            let b = sheets.address(bed, triangle.texture_tile);
            triangle.texture_materials = Some([primary, bed, primary]);
            triangle.texture_uv = a;
            // Identical coherent addresses need one sample, not three reads of
            // the same bed (especially once each minified read is filtered).
            triangle.texture_blend = a
                .zip(b)
                .filter(|(a, b)| distinct(primary, bed, a, b))
                .map(|(a, b)| [b, a]);
            continue;
        }
        let materials = triangle.texture_materials.unwrap_or([triangle.material; 3]);
        let mut frames = [None; 3];
        for index in 0..3 {
            frames[index] = sheets.address(materials[index], triangle.texture_tile);
        }
        triangle.texture_uv = frames[0];
        triangle.texture_blend = match frames {
            [Some(a), Some(b), Some(c)]
                if distinct(materials[0], materials[1], &a, &b)
                    || distinct(materials[0], materials[2], &a, &c) =>
            {
                Some([b, c])
            }
            _ => None,
        };
    }
}

/// Procedural appearance kernel mirrored by both GPU fragment shaders.
/// Dirt/water luminance supplies bounded detail; no source-art identity changes.
pub(crate) fn procedural_tint(texel: [u8; 4], tint: u8) -> [u8; 4] {
    let ramp = matches!(tint, 21..=26);
    let tint = if ramp { tint - 16 } else { tint };
    let detail = (f32::from(texel[0]) + f32::from(texel[1]) + f32::from(texel[2])) / 3.0;
    let (base, amount, shade) = match tint {
        5 => ([0.18; 3], 0.55, 1.0),
        6 => ([0.82, 0.835, 0.85], 0.14, 1.0),
        7 => ([0.18; 3], 0.55, 0.72),
        8 => ([0.42, 0.57, 0.65], 0.20, 1.0),
        9 => ([0.10, 0.08, 0.05], 0.35, 1.0),
        10 => ([0.22, 0.36, 0.33], 0.25, 1.0),
        12 => ([0.18; 3], 0.55, 0.78),
        _ => return texel,
    };
    // Combine face lighting before the sole byte rounding, not after tinting.
    let shade = shade
        * if ramp {
            if tint == 6 { 0.98 } else { 0.92 }
        } else {
            1.0
        };
    [
        ((base[0] * 255.0 + detail * amount) * shade).round() as u8,
        ((base[1] * 255.0 + detail * amount) * shade).round() as u8,
        ((base[2] * 255.0 + detail * amount) * shade).round() as u8,
        texel[3],
    ]
}

/// Frames and topology: terrain groups 0–11, grass fallback 12,
/// optional water/ice sheets 13–15, DAT foundation 16, marsh shallows 17
/// the road ground 18 and the unseeded farm 19.
#[inline(never)]
pub(crate) fn terrain_group(
    art: &GameArt,
    material: u8,
) -> Option<(usize, &[GameFrame], Option<crate::TerrainTopology>)> {
    let (group, frames, topology) = terrain_group_all(art, material)?;
    let range = topology.map_or(Some(0..frames.len()), |t| t.active(frames.len()))?;
    Some((group, &frames[range], topology))
}

fn terrain_group_all(
    art: &GameArt,
    material: u8,
) -> Option<(usize, &[GameFrame], Option<crate::TerrainTopology>)> {
    if material == WORN {
        let (frames, topology) = &art.scenery.worn_road;
        if frames.is_empty() {
            return terrain_group_all(art, 2);
        }
        return Some((usize::from(WORN), frames, *topology));
    }
    if is_farm_field(material) {
        let (frames, topology) = &art.scenery.farm_seedbed;
        if material == UNSEEDED_FARM_FIELD && !frames.is_empty() {
            return Some((19, frames, *topology));
        }
        if !art.foundation.0.is_empty() {
            return Some((16, &art.foundation.0, art.foundation.1));
        }
    }
    // Snow and rock own distinct native sheets; ice is an optional water sheet.
    // Missing forest art uses dirt uniformly: no 8×8 parity substitution.
    // Water classes: the light shallow sheet is terrain group 5; medium,
    // deep and walkable marsh use their optional sheets. AoK terrain 4
    // (Shallows / g_sha, SLP 15014) distinguishes water that can be waded.
    let depth = match material {
        5 => Some(0),
        11 => Some(1),
        8 => Some(2),
        12 => Some(3),
        18 => Some(4),
        _ => None,
    }
    .filter(|slot: &usize| !art.water_depth[*slot].0.is_empty());
    if let Some(slot) = depth {
        let sheet = &art.water_depth[slot];
        return Some((
            if slot >= 3 { 14 + slot } else { 13 + slot },
            &sheet.0,
            sheet.1,
        ));
    }
    // Regional DE ground (scene 20–23: savannah, cracked desert, jungle grass,
    // flower grass) keeps its own directory group and terrain slot 12–15.
    if (REGIONAL_GROUND..REGIONAL_GROUND + 4).contains(&material) {
        let slot = usize::from(material) - 8;
        if !art.terrain[slot].is_empty() {
            return Some((
                usize::from(material),
                &art.terrain[slot],
                art.terrain_topology[slot],
            ));
        }
    }
    let material = usize::from(match material {
        // A pack without the sheet draws dry grass, sand, grass and grass.
        20 => 1,
        21 => 3,
        22 | 23 => 0,
        7 if !art.terrain[11].is_empty() => 11,
        4 if !art.terrain[4].is_empty() => 4,
        4 | 7 | 9 | 18 | UNSEEDED_FARM_FIELD => 2,
        8 | 10..=12 => 5,
        6 if art.terrain[6].is_empty() => 2,
        // Ground variety (scene 13–16, groups 7–10) draws its base sheet when
        // a pack lacks the variant: dry grass, grass, grass and sand.
        13..=16 if !art.terrain[usize::from(material) - 6].is_empty() => material - 6,
        13 => 1,
        14 | 15 => 0,
        16 => 3,
        _ => material,
    });
    match art.terrain.get(material) {
        Some(frames) if !frames.is_empty() => {
            Some((material, frames, art.terrain_topology[material]))
        }
        _ if !art.grass.is_empty() => Some((12, &art.grass, art.terrain_topology[0])),
        _ => None,
    }
}

/// The frame a world tile owns: authored sheet phase, else a coordinate hash.
pub(crate) fn frame_index(
    topology: Option<crate::TerrainTopology>,
    tile: [i32; 2],
    frames: usize,
) -> usize {
    topology
        .and_then(|topology| topology.periodic_frame(tile[0], tile[1], frames))
        .unwrap_or_else(|| {
            tile[0]
                .wrapping_mul(7)
                .wrapping_add(tile[1].wrapping_mul(13))
                .unsigned_abs() as usize
                % frames
        })
}

pub(crate) fn terrain_texture_frame(
    art: &GameArt,
    material: u8,
    tile: [i32; 2],
) -> Option<GameFrame> {
    let (_, frames, topology) = terrain_group(art, material)?;
    frames
        .get(frame_index(topology, tile, frames.len()))
        .copied()
}

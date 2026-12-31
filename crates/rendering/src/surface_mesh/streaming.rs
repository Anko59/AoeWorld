//! View-dependent native terrain demand within a fixed part of the shared LRU.
use super::{appearance::terrain_group, *};
use crate::TerrainTopology;
use std::collections::BTreeSet;
mod samples;
use samples::Coverage;
pub use samples::{GroundPatch, SceneGround};
const TERRAIN_BYTES: usize = 16 * 1024 * 1024;
fn level(art: &mut GameArt, value: u8) {
    for topology in art
        .terrain_topology
        .iter_mut()
        .chain(art.water_depth.iter_mut().map(|s| &mut s.1))
        .chain(std::iter::once(&mut art.foundation.1))
        .chain(std::iter::once(&mut art.scenery.farm_seedbed.1))
        .chain(std::iter::once(&mut art.scenery.worn_road.1))
    {
        if let Some(TerrainTopology::Dds { size, level, .. }) = topology {
            *level = value.min((size[0].max(size[1]).ilog2().saturating_sub(4)) as u8);
        }
    }
}
type Groups<'a> =
    [Option<(usize, &'a [crate::GameFrame], Option<TerrainTopology>)>; directory::MATERIALS];

/// Identity of the sheets one density level reads.
fn identity(groups: &Groups<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for group in groups {
        group
            .map(|(id, frames, _)| {
                let ends = [frames.first(), frames.last()].map(|f| f.map(|f| f.stream));
                (id, frames.as_ptr() as usize, frames.len(), ends)
            })
            .hash(&mut hash);
    }
    hash.finish()
}

/// Padded RGBA bytes of the colour plane. Keep this in step with
/// aoe_assets::catalog::packing::residency::tile_size. The matching
/// mask plane has a separate, equally sized share of the atlas.
pub(super) fn colour_bytes([width, height]: [f32; 2]) -> usize {
    let aligned = |side: f32, step| ((side as usize + 4).div_ceil(step) * step).max(32);
    aligned(width, 16) * aligned(height, 8) * 4
}

/// Streamed frames the samples read, each with its padded atlas bytes. A frame
/// can be reported more than once.
fn scan<'t>(
    groups: &Groups<'_>,
    terrain: impl Iterator<Item = &'t SceneTerrain>,
    shelf_needed: bool,
    mut add: impl FnMut(u32, usize),
) {
    let mut complete = [false; directory::MATERIALS];
    for tile in terrain {
        #[cfg(feature = "frame-bench")]
        crate::frame_cost::add(crate::frame_cost::Counter::TerrainDemandTiles, 1);
        // Neighbouring materials participate in blends, including forest beds.
        let road = tile
            .appearance
            .filter(|a| a.road != 0)
            .map(|a| appearance::road_sheet(a.road));
        // The coastal spline has a two-tile radius. A deep shelf can
        // cross medium water directly into the shallows at the bank.
        let water = appearance::water_material(tile.material);
        let shelf = (water && shelf_needed)
            .then_some([10, 5])
            .into_iter()
            .flatten()
            .filter(|&m| m != tile.material);
        for material in [tile.material, 0, 2, 6]
            .into_iter()
            .chain(road)
            .chain(shelf)
        {
            let Some((_, frames, Some(t @ TerrainTopology::Dds { .. }))) =
                groups.get(usize::from(material)).copied().flatten()
            else {
                continue;
            };
            // A coarse mip often fits a single cell. The first visible
            // tile that references the sheet already demands all of it.
            if complete[usize::from(material)] {
                continue;
            }
            complete[usize::from(material)] = frames.len() == 1;
            let Some((grid, period)) = t.grid() else {
                continue;
            };
            let radius = if shelf_needed && water && matches!(material, 5 | 10 | 11) {
                2.0
            } else {
                1.0
            };
            let lo = [0, 1].map(|i| {
                ((tile.position[i] - radius) * f64::from(grid[i]) / f64::from(period[i])).floor()
                    as i32
            });
            let hi = [0, 1].map(|i| {
                ((tile.position[i] + radius + 1.0) * f64::from(grid[i]) / f64::from(period[i]))
                    .floor() as i32
            });
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    let index = y.rem_euclid(i32::from(grid[1])) as usize * usize::from(grid[0])
                        + x.rem_euclid(i32::from(grid[0])) as usize;
                    let frame = frames[index];
                    if frame.stream != 0 {
                        add(frame.stream, colour_bytes(frame.size));
                    }
                }
            }
        }
    }
}

/// The sheets the far view takes its colours from, each with the stream of its
/// smallest picture: the whole texture at 16 pixels. Sheets that are not
/// streamed have none.
pub fn ground_colour_streams(art: &GameArt) -> Vec<(u8, u32)> {
    [0, 1, 2, 3, 4, 6, 7, 13, 14, 15, 16, 17, 20, 21, 22, 23]
        .into_iter()
        .filter_map(|sheet| {
            let (_, frames, _) = super::appearance::terrain_group_all(art, sheet)?;
            let stream = frames.last()?.stream;
            (stream != 0).then_some((sheet, stream))
        })
        .collect()
}

/// Retain every native level in metadata, request only cells visible at the
/// current projected texel density. Coarsen if the working set exceeds 16 MiB.
pub fn scene_terrain_frames<'a>(
    art: &mut GameArt,
    terrain: impl Into<SceneGround<'a>>,
    camera: SceneCamera,
) -> Vec<u32> {
    frames(art, terrain.into(), camera, true)
}

pub(super) fn frames(
    art: &mut GameArt,
    terrain: SceneGround<'_>,
    camera: SceneCamera,
    coast: bool,
) -> Vec<u32> {
    if !art
        .terrain_topology
        .iter()
        .any(|t| matches!(t, Some(TerrainTopology::Dds { .. })))
    {
        return Vec::new();
    }
    let projection = Camera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: camera.focus_elevation_meters,
    };
    let margin = 128.0 * camera.zoom;
    let shown = |tile: &&SceneTerrain| {
        let screen = projection.world_to_screen_at_height(tile.position, tile.elevation_meters);
        !(screen.x < -margin
            || screen.y < -margin
            || screen.x > camera.viewport[0] + margin
            || screen.y > camera.viewport[1] + margin)
    };
    // A uniform sea needs just its own depth. Decide across patches:
    // a bank can run exactly between two otherwise uniform chunks.
    let shelf = match terrain {
        _ if !coast => false,
        SceneGround::Tiles(tiles) => !tiles.first().is_some_and(|first| {
            matches!(first.material, 5 | 10 | 11)
                && tiles.iter().all(|t| t.material == first.material)
        }),
        SceneGround::Patches(patches) => {
            let mut visible = patches
                .iter()
                .filter(|p| p.coverage(projection, margin) != Coverage::Outside);
            !visible
                .next()
                .and_then(|p| p.uniform_water)
                .is_some_and(|m| visible.all(|p| p.uniform_water == Some(m)))
        }
    };
    // DE's native 2x ground has about 205 texels per DAT tile; our tile is 32 px.
    let mut density = 6.4 / camera.zoom.max(0.01);
    let mut initial = 0;
    while initial < 8 && density >= 2.0 {
        density *= 0.5;
        initial += 1;
    }
    for candidate in initial.min(8)..=8 {
        level(art, candidate);
        let groups: Groups<'_> = std::array::from_fn(|m| terrain_group(art, m as u8));
        let mut seen = [false; directory::MATERIALS];
        let mut directory_cells = 0;
        for (group, frames, _) in groups.iter().flatten() {
            if !seen[*group] {
                seen[*group] = true;
                directory_cells += frames.len();
            }
        }
        let mut required = BTreeSet::new();
        let mut bytes = 0;
        let mut add = |stream, size| {
            if required.insert(stream) {
                bytes += size;
            }
        };
        match terrain {
            SceneGround::Tiles(tiles) => scan(&groups, tiles.iter().filter(shown), shelf, &mut add),
            SceneGround::Patches(patches) => {
                let sheets = identity(&groups) ^ u64::from(shelf);
                for patch in patches {
                    match patch.coverage(projection, margin) {
                        Coverage::Outside => {}
                        Coverage::Partial => {
                            scan(&groups, patch.tiles().iter().filter(shown), shelf, &mut add);
                        }
                        Coverage::Inside => {
                            let frames = patch.demand(candidate, sheets, |tiles| {
                                let mut found = std::collections::BTreeMap::new();
                                scan(&groups, tiles.iter(), shelf, |stream, size| {
                                    found.insert(stream, size);
                                });
                                found.into_iter().collect()
                            });
                            for &(stream, size) in &*frames {
                                add(stream, size);
                            }
                        }
                    }
                }
            }
        }
        if (bytes <= TERRAIN_BYTES && directory_cells <= directory::MAX_CELLS) || candidate == 8 {
            return required.into_iter().collect();
        }
    }
    Vec::new()
}

//! Refine road and field boundaries and mountain blending bands within the mesh budget.
use super::*;
use appearance::has_footprint;
use std::collections::{HashMap, hash_map::Entry};

// One count per patch regardless of how many kinds of painted ground exist.
// A patch containing several kinds can never be drawn as a single sheet.
#[derive(Clone, Copy, Default)]
struct Footprint {
    count: usize,
    material: Option<u8>,
}

impl Footprint {
    fn add(&mut self, material: u8) {
        if self.count == 0 {
            self.material = Some(material);
        } else if self.material != Some(material) {
            self.material = None;
        }
        self.count += 1;
    }

    fn uniform(self, area: usize) -> Option<u8> {
        self.material.filter(|_| self.count == area)
    }
}

pub(super) struct Patches {
    grid: CellGrid,
    mixed: Vec<bool>,
    sheets: Vec<u32>,
    refinement: i32,
    footprint_patches: Vec<Footprint>,
    footprint_refinement: i32,
    footprint_tiles: HashMap<[i32; 2], u8>,
    roads: HashMap<[i32; 2], SceneTerrain>,
}

impl Patches {
    pub(super) fn surface(
        &self,
        sample: &mut SceneTerrain,
        texture_tile: [i32; 2],
        size: i32,
        step: i32,
        footprint: Option<u8>,
    ) -> u16 {
        // Refine the geometry like a footprint but retain the ground
        // under the band for normal mixing, tint and canopy shading.
        let mut road = 0;
        if step == 1
            && size > 1
            && let Some(source) = self.roads.get(&texture_tile)
        {
            sample.material = source.material;
            sample.appearance = source.appearance;
            sample.surface.water = source.surface.water;
            sample.surface.kind = source.surface.kind;
            road = source.appearance.map_or(0, |a| a.road);
        } else if size == 1 {
            road = sample.appearance.map_or(0, |a| a.road);
        } else if let Some(material) = footprint {
            sample.material = material;
            sample.appearance = None;
            sample.surface.water = 0;
            if sample.surface.is_cliff() {
                sample.surface.kind = SceneTerrainSurface::PLATEAU;
            }
        } else if appearance::has_footprint(sample.material) {
            sample.material = 2;
        }
        road
    }

    pub(super) fn tiles(
        &self,
        tile: [i32; 2],
        divisions: i32,
    ) -> impl Iterator<Item = ([i32; 2], i32, Option<u8>)> + '_ {
        // Tiled faces already sample a native frame at each world tile.
        // On a single sheet the four patches share both planes of the
        // parent cell, so keep just those planes to pay for road edges.
        let joined = !self.sheets.is_empty()
            && grid_index(self.grid, tile).is_some_and(|i| {
                let below = i + self.grid.width;
                let sheet = self.sheets[i];
                sheet.is_power_of_two()
                    && [i + 1, below, below + 1]
                        .into_iter()
                        .all(|j| self.sheets[j] == sheet)
            });
        let count = if joined { 1 } else { divisions * divisions };
        (0..count).flat_map(move |patch| {
            let origin = [
                tile[0] + patch % divisions * self.grid.size,
                tile[1] + patch / divisions * self.grid.size,
            ];
            let index = grid_index(self.grid, origin);
            let footprint = index
                .and_then(|index| self.footprint_patches.get(index))
                .copied()
                .unwrap_or_default();
            let full = (self.grid.size as usize).saturating_pow(2);
            let uniform = footprint.uniform(full);
            let refinement = if uniform.is_some() {
                1
            } else if footprint.count != 0 {
                self.footprint_refinement
            } else if index.is_some_and(|index| self.mixed[index]) {
                self.refinement
            } else {
                1
            };
            let step = if joined {
                self.grid.size * divisions
            } else {
                self.grid.size / refinement
            };
            (0..refinement * refinement).map(move |sub| {
                let tile = [
                    origin[0] + sub % refinement * step,
                    origin[1] + sub / refinement * step,
                ];
                let material = if footprint.count == 0 {
                    None
                } else {
                    uniform.or_else(|| self.footprint_tiles.get(&tile).copied())
                };
                (tile, step, material)
            })
        })
    }
}

pub(super) fn plan(
    terrain: &[SceneTerrain],
    grid: CellGrid,
    divisions: i32,
    cells: &[Option<CellSample>],
    base: usize,
    region: Option<TileRect>,
) -> Patches {
    let patch_grid = CellGrid {
        min: grid.min,
        size: grid.size / divisions,
        width: grid.width * divisions as usize,
        height: grid.height * divisions as usize,
    };
    // Store per-patch masks and only the road and farm tiles inside these bounds.
    let len = patch_grid.width * patch_grid.height;
    let mut masks = vec![0_u32; len];
    let join = region.is_some() && divisions == 2 && patch_grid.size > 1;
    let mut footprint_patches = Vec::new();
    let mut roads = HashMap::new();
    let mut footprint_tiles = HashMap::new();
    if grid.size > 1 {
        for sample in terrain {
            let tile = tile_key(sample.position);
            let road = sample.appearance.is_some_and(|a| a.road != 0);
            if road || has_footprint(sample.material) {
                // The halo supplies elevations and blend weights, but its
                // footprints never emit faces or consume refinement budget.
                if region.is_none_or(|rect| rect.contains(TileCoord::new(tile[0], tile[1])))
                    && let Some(index) = grid_index(patch_grid, cell_key(tile, patch_grid.size))
                    && let Entry::Vacant(entry) = footprint_tiles.entry(tile)
                {
                    let material = if road {
                        appearance::ROAD
                    } else {
                        sample.material
                    };
                    entry.insert(material);
                    if footprint_patches.is_empty() {
                        footprint_patches.resize(len, Footprint::default());
                    }
                    footprint_patches[index].add(material);
                    if road {
                        // Even a full block can have different joins on each square.
                        footprint_patches[index].material = None;
                        roads.insert(tile, *sample);
                    }
                }
                continue;
            }
            if patch_grid.size == 1 {
                continue;
            }
            let ground = mix::ground(sample);
            if ground.is_none() && !join {
                continue;
            }
            let bit = ground
                .and_then(|(material, _)| 1_u32.checked_shl(u32::from(material)))
                .unwrap_or_default();
            // The high bit only rules out joining. It is not a material.
            let keep = join
                && (ground.is_none_or(|(_, floor)| floor != 0)
                    || sample.surface.is_cliff()
                    || sample.material == 11);
            // Include the incident-cell halo at each patch's boundary. An
            // interior border also marks its patch even if no corner sees it.
            let side = patch_grid.size;
            let first = cell_key(tile.map(|value| value.saturating_sub(1)), side);
            let last = cell_key(tile.map(|value| value.saturating_add(1)), side);
            for y in (first[1]..=last[1]).step_by(side as usize) {
                for x in (first[0]..=last[0]).step_by(side as usize) {
                    if let Some(index) = grid_index(patch_grid, [x, y]) {
                        masks[index] |= bit | (u32::from(keep) << 31);
                    }
                }
            }
        }
    }
    const WATER: u32 = (1 << 5) | (1 << 10) | (1 << 12);
    let mut mixed = Vec::with_capacity(len);
    for (index, bits) in masks.iter_mut().enumerate() {
        let mask = *bits & !(1 << 31);
        mixed.push(
            (mask & ((1 << 4) | (1 << 7)) != 0 && mask.count_ones() > 1)
                || (region.is_some() && mask & WATER != 0 && mask & !WATER != 0),
        );
        if *bits != mask || footprint_patches.get(index).is_some_and(|p| p.count != 0) {
            *bits = 0;
        }
    }
    let (mut footprint_boundaries, mut material_boundaries) = (0, 0);
    let full = (patch_grid.size as usize).saturating_pow(2);
    for (index, mixed) in mixed.iter().enumerate() {
        let footprint = footprint_patches.get(index).copied().unwrap_or_default();
        let tile = grid_cell(patch_grid, index);
        if grid_index(grid, cell_key(tile, grid.size)).is_some_and(|i| cells[i].is_some()) {
            footprint_boundaries +=
                usize::from(footprint.count != 0 && footprint.uniform(full).is_none());
            material_boundaries += usize::from(footprint.count == 0 && *mixed);
        }
    }
    let (footprint_refinement, footprint_extra) = refinement(
        patch_grid.size,
        footprint_boundaries,
        MAX_SURFACE_TRIANGLES.saturating_sub(base),
    );
    let footprint_step = patch_grid.size / footprint_refinement;
    if footprint_step > 1 {
        let mut coarse = HashMap::<_, u8>::new();
        for (tile, material) in footprint_tiles {
            // The whole-view fallback may exhaust its budget. Never expand
            // a single road tile to fill a coarse patch. Uniform roads are
            // already handled by the footprint above.
            if material == appearance::ROAD {
                continue;
            }
            // Keep a planted field when both states share one budgeted patch.
            coarse
                .entry(cell_key(tile, footprint_step))
                .and_modify(|old| *old = (*old).min(material))
                .or_insert(material);
        }
        footprint_tiles = coarse;
    }
    let (refinement, _) = refinement(
        patch_grid.size,
        material_boundaries,
        MAX_SURFACE_TRIANGLES.saturating_sub(base.saturating_add(footprint_extra)),
    );
    Patches {
        grid: patch_grid,
        mixed,
        sheets: if join { masks } else { Vec::new() },
        refinement,
        footprint_patches,
        footprint_refinement,
        footprint_tiles,
        roads,
    }
}

fn refinement(mut factor: i32, patches: usize, available: usize) -> (i32, usize) {
    loop {
        let extra = (factor as usize)
            .saturating_pow(2)
            .saturating_sub(1)
            .saturating_mul(patches)
            .saturating_mul(2);
        if extra <= available {
            return (factor, extra);
        }
        factor /= 2;
    }
}

use super::*;

// SceneTerrainSurface encodes aoe_map::WaterKind, independently of shore art.
const OCEAN: u8 = 4;

// Count every source tile in each of the four incident cells. A missing
// neighbor cannot certify open water. Include off-screen halo samples.
pub(super) fn vertices(terrain: &[SceneTerrain], grid: CellGrid) -> Vec<bool> {
    if !terrain.iter().any(|s| s.surface.water == OCEAN) {
        return Vec::new();
    }
    let mut counts = vec![0_u32; (grid.width + 1) * (grid.height + 1)];
    for sample in terrain.iter().filter(|s| s.surface.water == OCEAN) {
        let cell = cell_key(tile_key(sample.position), grid.size);
        for point in cell_vertices(cell, grid.size) {
            if let Some(index) = coarse_vertex_index(grid, point) {
                counts[index] += 1;
            }
        }
    }
    let required = 4 * i64::from(grid.size).pow(2);
    counts
        .into_iter()
        .map(|n| i64::from(n) == required)
        .collect()
}

pub(super) fn flatten_fine(
    terrain: &[SceneTerrain],
    grid: CellGrid,
    cells: &mut [Option<CellSample>],
) {
    let open = vertices(terrain, grid);
    if open.is_empty() {
        return;
    }
    for cell in cells.iter_mut().flatten() {
        let surface = &mut cell.sample.surface;
        if surface.water != OCEAN {
            continue;
        }
        for (height, point) in surface
            .corner_game_height_levels
            .iter_mut()
            .zip(cell_vertices(cell.source_tile, 1))
        {
            if coarse_vertex_index(grid, point).is_some_and(|i| open[i]) {
                *height = 0;
            }
        }
        cell.sample.elevation_meters = sample_surface_height(
            surface.corner_game_height_levels,
            surface.triangulation,
            0.5,
            0.5,
        );
    }
}

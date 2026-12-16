//! Ground detail shares the unchanged allocation with terrain closing faces.
use super::*;

pub(super) fn subdivisions(cells: &[Option<CellSample>], grid: CellGrid, skirts: usize) -> i32 {
    let mut divisions = appearance::texture_subdivisions(grid.size, cells.len());
    // Fine cells are budgeted by their actual tops and closing edges before
    // rendering. Coarse cells also reserve their possible closing faces.
    if divisions == 1 {
        return divisions;
    }
    while divisions > 1
        && cells
            .len()
            .saturating_mul(2)
            .saturating_mul(divisions as usize)
            .saturating_mul(divisions as usize)
            .saturating_add(skirts)
            > MAX_SURFACE_TRIANGLES
    {
        divisions /= 2;
    }
    divisions
}

#[inline(never)]
pub(super) fn surface_counts(cells: &[Option<CellSample>], grid: CellGrid) -> (usize, usize) {
    let mut tops = 0;
    let mut skirts = 0;
    for (index, cell) in cells.iter().enumerate() {
        let Some(cell) = cell else { continue };
        tops += 2;
        let tile = grid_cell(grid, index);
        for offset in [[grid.size, 0], [0, grid.size]] {
            let Some(neighbor) =
                grid_neighbor(cells, grid, [tile[0] + offset[0], tile[1] + offset[1]])
            else {
                continue;
            };
            let sample = cell.sample;
            if !closing_edge(sample, *neighbor, grid.size) {
                continue;
            }
            let eligible = if grid.size == 1 {
                let a = displayed_heights(sample, tile, grid, None);
                let b = displayed_heights(
                    *neighbor,
                    [tile[0] + offset[0], tile[1] + offset[1]],
                    grid,
                    None,
                );
                if offset[0] != 0 {
                    a[1] != b[0] || a[2] != b[3]
                } else {
                    a[2] != b[1] || a[3] != b[0]
                }
            } else {
                true
            };
            if eligible {
                // Each eligible edge emits at most two triangles, including
                // crossed sheets. Equal heights can use less than this reserve.
                skirts += 2;
            }
        }
    }
    (tops, skirts)
}

pub(super) fn closing_edge(a: SceneTerrain, b: SceneTerrain, size: i32) -> bool {
    if a.surface.water != 0 && b.surface.water != 0 {
        return water_surface_level(a) != water_surface_level(b);
    }
    let (a, b) = (a.surface, b.surface);
    if a.water != 0 || b.water != 0 {
        return true;
    }
    if size == 1 {
        a.is_cliff() || b.is_cliff()
    } else {
        a.kind == SceneTerrainSurface::CLIFF_LEDGE || b.kind == SceneTerrainSurface::CLIFF_LEDGE
    }
}

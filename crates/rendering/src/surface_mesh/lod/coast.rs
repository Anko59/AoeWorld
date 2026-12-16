//! Unit water faces and their closing edges use the same source lattice.
use super::*;

pub(super) fn surface(
    mut sample: SceneTerrain,
    tile: [i32; 2],
    step: i32,
    grid: CellGrid,
    cells: &[Option<CellSample>],
    coarse: Option<&CoarseHeights>,
    shore: Option<&chunk::ShoreMaterials>,
) -> SkirtSurface {
    let origin = cell_key(tile, grid.size);
    if let Some(shore) = shore {
        shore.preserve(tile, &mut sample);
    }
    let heights = if grid.size == 1 {
        displayed_heights(sample, tile, grid, cells, None)
    } else if let Some(level) = water_level(&sample) {
        // No junction lies on a simplified patch, including its perimeter.
        // Its fine neighbours therefore meet a constant edge.
        if let Some(shore) = shore {
            cell_vertices(tile, 1).map(|v| shore.height(v).unwrap_or(level))
        } else {
            [level; 4]
        }
    } else {
        let corners = displayed_heights(sample, origin, grid, cells, coarse);
        cell_vertices(tile, step).map(|[x, y]| {
            sample_float_surface_height(
                corners,
                sample.surface.triangulation,
                f64::from(x - origin[0]) / f64::from(grid.size),
                f64::from(y - origin[1]) / f64::from(grid.size),
            )
        })
    };
    SkirtSurface { sample, heights }
}

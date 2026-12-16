use super::*;
use aoe_core::{Camera, TileCoord, TileRect};
mod banks;
mod budget;
mod chunk;
pub use chunk::{chunk_surface_halo, chunk_surface_triangles};
mod cliffs;
mod coast;
mod grid;
use grid::*;
mod landscape;
mod patches;
mod shade;

#[cfg(test)]
#[path = "lod_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
struct CellSample {
    source_tile: [i32; 2],
    sample: SceneTerrain,
    distance: f64,
}

#[derive(Clone, Copy)]
struct CellGrid {
    min: [i32; 2],
    size: i32,
    width: usize,
    height: usize,
}

struct CoarseHeights {
    vertices: Vec<(f64, u32)>,
    fallback: f64,
}

pub fn projected_surface_triangles(
    terrain: &[SceneTerrain],
    scene_camera: SceneCamera,
) -> Vec<ProjectedSurfaceTriangle> {
    if terrain.is_empty() {
        return Vec::new();
    }
    let camera = Camera {
        center: scene_camera.center,
        zoom: scene_camera.zoom,
        viewport: scene_camera.viewport,
        focus_elevation_meters: scene_camera.focus_elevation_meters,
    };
    let (bounds, visible) = visible_tiles(terrain, &camera);
    if bounds[0][0] > bounds[1][0] {
        return Vec::new();
    }
    let mut size = 1;
    let (grid, cells, bank_cells, tops, skirts) = loop {
        let grid = loop {
            if let Some(grid) = visible_grid(bounds, size) {
                break grid;
            }
            if size >= i32::MAX / 2 {
                return Vec::new();
            }
            size *= 2;
        };
        let (cells, bank_cells) = sampled_cells(terrain, &visible, grid);
        let (tops, skirts) = budget::surface_counts(&cells, grid);
        if size == 1 && tops + skirts > MAX_SURFACE_TRIANGLES {
            size = 2;
            continue;
        }
        break (grid, cells, bank_cells, tops, skirts);
    };
    let divisions = budget::subdivisions(&cells, grid, skirts);
    let samples = MeshSamples {
        grid,
        cells,
        bank_cells,
        tops,
        skirts,
        divisions,
    };
    mesh_surfaces(terrain, &camera, samples, None, true)
}

struct MeshSamples {
    grid: CellGrid,
    cells: Vec<Option<CellSample>>,
    bank_cells: Vec<Option<CellSample>>,
    tops: usize,
    skirts: usize,
    divisions: i32,
}

fn mesh_surfaces(
    terrain: &[SceneTerrain],
    camera: &Camera,
    samples: MeshSamples,
    region: Option<TileRect>,
    refined: bool,
) -> Vec<ProjectedSurfaceTriangle> {
    let MeshSamples {
        grid,
        cells,
        bank_cells,
        tops,
        skirts,
        divisions,
    } = samples;
    let size = grid.size;
    let coarse_heights = (size > 1).then(|| shared_coarse_heights(terrain, &cells, grid));
    let base = tops * (divisions * divisions) as usize + skirts;
    let capacity = region.map_or(base, |rect| {
        let tiles = rect.width().unsigned_abs().div_ceil(size as u32)
            * rect.height().unsigned_abs().div_ceil(size as u32);
        tiles as usize * (2 * (divisions * divisions) as usize + 2)
    });
    let mut result = Vec::with_capacity(capacity.min(MAX_SURFACE_TRIANGLES));
    let patches = patches::plan(terrain, grid, divisions, &cells, base, region.is_some());
    let shore = (size > 1)
        .then(|| chunk::ShoreMaterials::new(terrain))
        .flatten();
    let surface = |sample, tile, step| {
        coast::surface(
            sample,
            tile,
            step,
            grid,
            &cells,
            coarse_heights.as_ref(),
            shore.as_ref().filter(|_| step == 1 && patches.unit(tile)),
        )
    };
    let corner_shades = refined.then(|| shade::mesh_shades(&cells, grid, coarse_heights.as_ref()));
    for (slot_index, candidate) in cells.iter().enumerate() {
        let Some(candidate) = candidate else {
            continue;
        };
        let tile = grid_cell(grid, slot_index);
        if region.is_some_and(|rect| !rect.contains(TileCoord::new(tile[0], tile[1]))) {
            continue;
        }
        let sample = candidate.sample;

        let lattice = corner_shades
            .as_ref()
            .filter(|_| !shade::unshaded(&sample))
            .map(|corner_shades| {
                let stride = grid.width + 1;
                let (x, y) = (slot_index % grid.width, slot_index / grid.width);
                let at = |dx: usize, dy: usize| corner_shades[(y + dy) * stride + x + dx];
                [at(0, 0), at(1, 0), at(1, 1), at(0, 1)]
            });
        let indices = if sample.surface.triangulation == 1 {
            [[0, 1, 3], [1, 2, 3]]
        } else {
            [[0, 1, 2], [0, 2, 3]]
        };
        for (texture_tile, step, farm) in patches.tiles(tile, divisions) {
            let SkirtSurface {
                mut sample,
                heights: patch_heights,
            } = surface(sample, texture_tile, step);
            if let Some(material) = farm {
                sample.material = material;
                sample.appearance = None;
                sample.surface.water = 0;
                if sample.surface.is_cliff() {
                    sample.surface.kind = SceneTerrainSurface::PLATEAU;
                }
            } else if size > 1 && appearance::is_farm_field(sample.material) {
                sample.material = 2;
            }
            let appearance = super::landscape::pack(sample.appearance);
            let color = surface_color(sample);
            let x = texture_tile[0] - tile[0];
            let y = texture_tile[1] - tile[1];
            let local_corners = [[x, y], [x + step, y], [x + step, y + step], [x, y + step]];
            let corners = projected_corners(camera, texture_tile, step, patch_heights);
            // Bilinear in the cell, so subdivided patches and neighbouring
            // cells compute the same value on every shared corner or edge.
            let mut codes = [0_i8; 4];
            if let Some(lattice) = lattice {
                for (code, [x, y]) in codes.iter_mut().zip(local_corners) {
                    let (fx, fy) = (
                        f64::from(x) as f32 / size as f32,
                        f64::from(y) as f32 / size as f32,
                    );
                    let top = (1.0 - fx) * lattice[0] + fx * lattice[1];
                    let bottom = (1.0 - fx) * lattice[3] + fx * lattice[2];
                    *code = relief::quantize((1.0 - fy) * top + fy * bottom);
                }
            }
            for (order, indices) in indices.into_iter().enumerate() {
                let mut face = ProjectedSurfaceTriangle {
                    points: [
                        corners[indices[0]],
                        corners[indices[1]],
                        corners[indices[2]],
                    ],
                    color,
                    appearance,
                    floor_strengths: None,
                    mix: [0; 6],
                    tile,
                    skirt: false,
                    // Physical cliff ledges keep their surrounding ground;
                    // closed vertical edges supply the native rock face.
                    material: sample.material,
                    // Coarse patches sample each world tile's native frame.
                    texture_mode: if step > 1 {
                        directory::TILED
                    } else {
                        texture_mode(sample.surface.triangulation, order as u8)
                    },
                    tint: if sample.surface.water != 0 {
                        0
                    } else {
                        match sample.surface.kind {
                            SceneTerrainSurface::RAMP => 1,
                            _ => 0,
                        }
                    },
                    texture_uv: None,
                    texture_blend: None,
                    texture_tile,
                    texture_materials: (sample.surface.water == 0
                        || appearance::water_material(sample.material))
                    .then_some([sample.material; 3]),
                    pickable: !sample.surface.is_cliff(),
                    order: order as u8,
                };
                let relief = indices.map(|index| codes[index]);
                // Flat ground keeps its colour bits and order untouched.
                if relief != [0; 3] {
                    face.set_relief(relief);
                }
                result.push(face);
            }
        }
        for (edge, offset) in [(Edge::East, [1, 0]), (Edge::South, [0, 1])] {
            let neighbor_tile = [tile[0] + offset[0] * size, tile[1] + offset[1] * size];
            let neighbor = grid_neighbor(&cells, grid, neighbor_tile);
            if patches.detailed(tile) || patches.detailed(neighbor_tile) {
                // Close actual unit shores, including shores inside this cell.
                let first = if patches.detailed(tile) { 1 } else { size };
                for depth in first..=size {
                    let Some(other) = (if depth == size {
                        neighbor
                    } else {
                        Some(&sample)
                    }) else {
                        continue;
                    };
                    for along in 0..size {
                        let at = [
                            tile[0] + offset[0] * (depth - 1) + offset[1] * along,
                            tile[1] + offset[1] * (depth - 1) + offset[0] * along,
                        ];
                        let next = [at[0] + offset[0], at[1] + offset[1]];
                        let a = surface(sample, at, 1);
                        let b = surface(*other, next, 1);
                        if budget::closing_edge(a.sample, b.sample, size) {
                            append_edge_skirt(&mut result, camera, at, 1, a, b, edge);
                        }
                    }
                }
            } else if let Some(other) =
                neighbor.filter(|other| budget::closing_edge(sample, **other, size))
            {
                append_edge_skirt(
                    &mut result,
                    camera,
                    tile,
                    size,
                    surface(sample, tile, size),
                    surface(*other, neighbor_tile, size),
                    edge,
                );
            }
        }
    }
    debug_assert!(result.len() <= MAX_SURFACE_TRIANGLES);
    if refined {
        appearance::assign_materials(&mut result, terrain);
        floor::assign(&mut result, terrain);
        mix::assign(&mut result, terrain);
    }
    cliffs::sculpt(&mut result, &cells, grid, camera);
    // Material support belongs to the original integer vertices. Bevel their
    // presentation only after the ground and water sheets have been assigned.
    if !bank_cells.is_empty() {
        for triangle in &mut result {
            banks::round(&mut triangle.points, &bank_cells, grid, camera);
        }
    }
    // Painter order is an average-depth approximation. Picking below uses the
    // depth at the hit point, so exact terrain-to-terrain occlusion is still
    // limited until the shared depth-buffer path lands.
    result.sort_unstable_by(|left, right| {
        average_depth(left)
            .total_cmp(&average_depth(right))
            .then(left.tile.cmp(&right.tile))
            .then(left.skirt.cmp(&right.skirt))
            .then(left.draw_order().cmp(&right.draw_order()))
    });
    result
}

fn shared_coarse_heights(
    terrain: &[SceneTerrain],
    cells: &[Option<CellSample>],
    grid: CellGrid,
) -> CoarseHeights {
    let vertex_width = grid.width + 1;
    let mut vertices = vec![(0.0, 0_u32); vertex_width * (grid.height + 1)];
    for sample in terrain {
        let tile = tile_key(sample.position);
        let points = cell_vertices(tile, 1);
        for (point, height) in points
            .into_iter()
            .zip(sample.surface.corner_game_height_levels)
        {
            if let Some(index) = coarse_vertex_index(grid, point) {
                vertices[index].0 += f64::from(height);
                vertices[index].1 += 1;
            }
        }
    }
    let mut total = 0.0;
    let mut count = 0_u32;
    for cell in cells.iter().flatten() {
        total += sample_surface_height(
            cell.sample.surface.corner_game_height_levels,
            cell.sample.surface.triangulation,
            0.5,
            0.5,
        );
        count += 1;
    }
    CoarseHeights {
        vertices,
        fallback: total / f64::from(count.max(1)),
    }
}

fn coarse_corner_heights(heights: &CoarseHeights, grid: CellGrid, cell: [i32; 2]) -> [f64; 4] {
    let vertices = cell_vertices(cell, grid.size);
    [
        coarse_height_at(heights, grid, vertices[0]),
        coarse_height_at(heights, grid, vertices[1]),
        coarse_height_at(heights, grid, vertices[2]),
        coarse_height_at(heights, grid, vertices[3]),
    ]
}

/// The one flat level a water sample displays at: its shared corner level,
/// or its centre elevation when sampled bathymetry disagrees.
fn water_surface_level(sample: SceneTerrain) -> f64 {
    let corners = sample.surface.corner_game_height_levels;
    if corners.windows(2).all(|pair| pair[0] == pair[1]) {
        f64::from(corners[0])
    } else {
        sample.elevation_meters
    }
}

fn displayed_heights(
    sample: SceneTerrain,
    tile: [i32; 2],
    grid: CellGrid,
    cells: &[Option<CellSample>],
    coarse: Option<&CoarseHeights>,
) -> [f64; 4] {
    if sample.surface.water != 0 {
        return cell_vertices(tile, grid.size)
            .map(|vertex| incident_water_height(cells, grid, vertex).expect("wet cell"));
    }
    let corners = corner_heights(sample.surface.corner_game_height_levels);
    match coarse {
        Some(_) if sample.surface.kind == SceneTerrainSurface::CLIFF_LEDGE => {
            [corners.into_iter().fold(f64::NEG_INFINITY, f64::max); 4]
        }
        Some(heights) => coarse_corner_heights(heights, grid, tile),
        None => corners,
    }
}

fn coarse_height_at(heights: &CoarseHeights, grid: CellGrid, point: [i32; 2]) -> f64 {
    let Some(index) = coarse_vertex_index(grid, point) else {
        return heights.fallback;
    };
    let (sum, count) = heights.vertices[index];
    if count == 0 {
        heights.fallback
    } else {
        sum / f64::from(count)
    }
}

fn coarse_vertex_index(grid: CellGrid, point: [i32; 2]) -> Option<usize> {
    let size = i64::from(grid.size);
    let x = i64::from(point[0]) - i64::from(grid.min[0]);
    let y = i64::from(point[1]) - i64::from(grid.min[1]);
    if x.rem_euclid(size) != 0 || y.rem_euclid(size) != 0 {
        return None;
    }
    let x = x / size;
    let y = y / size;
    if x < 0 || y < 0 || x > grid.width as i64 || y > grid.height as i64 {
        return None;
    }
    Some(y as usize * (grid.width + 1) + x as usize)
}

fn cell_vertices(tile: [i32; 2], size: i32) -> [[i32; 2]; 4] {
    [
        tile,
        [tile[0] + size, tile[1]],
        [tile[0] + size, tile[1] + size],
        [tile[0], tile[1] + size],
    ]
}

fn average_depth(triangle: &ProjectedSurfaceTriangle) -> f64 {
    triangle
        .points
        .iter()
        .map(|point| surface_depth(point.world))
        .sum::<f64>()
        / 3.0
}

fn texture_mode(triangulation: u8, order: u8) -> u8 {
    match (triangulation, order) {
        (0, 0) => 0,
        (0, _) => 1,
        (_, 0) => 2,
        _ => 3,
    }
}

// Keep the bounded sampling pass shared by fine and coarse grid retries.
#[inline(never)]
fn sampled_cells(
    terrain: &[SceneTerrain],
    visible: &[bool],
    grid: CellGrid,
) -> (Vec<Option<CellSample>>, Vec<Option<CellSample>>) {
    let size = grid.size;
    let mut cells = vec![None; grid.width * grid.height];
    let mut bank_cells = if size == 1 && terrain.iter().any(|s| s.surface.water == 3) {
        vec![None; cells.len()]
    } else {
        Vec::new()
    };
    let mut owners = if terrain.iter().any(|sample| sample.appearance.is_some()) {
        vec![None; cells.len()]
    } else {
        Vec::new()
    };
    for (sample, &visible) in terrain.iter().zip(visible) {
        let tile = tile_key(sample.position);
        let cell = cell_key(tile, size);
        let Some(index) = grid_index(grid, cell) else {
            continue;
        };
        let center = cell_center(cell, size);
        let sample_center = [f64::from(tile[0]) + 0.5, f64::from(tile[1]) + 0.5];
        let dx = sample_center[0] - center[0];
        let dy = sample_center[1] - center[1];
        let candidate = CellSample {
            source_tile: tile,
            sample: *sample,
            distance: dx.mul_add(dx, dy * dy),
        };
        if !bank_cells.is_empty() {
            landscape::retain_best(&mut bank_cells[index], candidate);
        }
        // Canonical appearance considers all inputs before fine visibility;
        // the geometry winner still uses the unchanged fine visibility test.
        if sample.appearance.is_some() {
            landscape::retain_best(&mut owners[index], candidate);
        }
        if visible {
            landscape::retain_best(&mut cells[index], candidate);
        }
    }

    landscape::assign(&mut cells, &owners);
    (cells, bank_cells)
}

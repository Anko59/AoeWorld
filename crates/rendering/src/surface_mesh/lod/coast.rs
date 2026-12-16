//! A coarse sheet has two guaranteed subdivisions along each edge. Where
//! shoreline preservation changes a subdivision's level or class, join the two sheets
//! there instead of extending the representative's wall across the shore.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Joins {
    vertices: HashMap<[i32; 2], f64>,
}

impl Joins {
    pub(super) fn plan(
        cells: &[Option<CellSample>],
        grid: CellGrid,
        patches: &patches::Patches,
        shore: Option<&chunk::ShoreMaterials>,
        coarse: Option<&CoarseHeights>,
    ) -> Self {
        let mut joins = Self::default();
        let (Some(shore), Some(coarse)) = (shore, coarse) else {
            return joins;
        };
        let level = |vertex| {
            incident_water_height(cells, grid, vertex)
                .unwrap_or_else(|| coarse_height_at(coarse, grid, vertex))
        };
        // Record only differences from the coarse sheet. A dry override
        // removes the representative's vote at all incident junctions.
        let mut overrides = HashMap::new();
        for (index, cell) in cells.iter().enumerate() {
            let Some(cell) = cell else { continue };
            let tile = grid_cell(grid, index);
            let representative = water_level(&cell.sample);
            for (at, step, farm) in patches.tiles(tile, 2) {
                let mut displayed = cell.sample;
                if step == 1 {
                    shore.preserve(at, &mut displayed);
                }
                let displayed = farm.is_none().then(|| water_level(&displayed)).flatten();
                if displayed == representative {
                    continue;
                }
                for y in at[1]..at[1] + step {
                    for x in at[0]..at[0] + step {
                        overrides.insert([x, y], displayed);
                    }
                }
            }
        }
        let displayed_level = |tile| {
            overrides.get(&tile).copied().unwrap_or_else(|| {
                grid_neighbor(cells, grid, cell_key(tile, grid.size)).and_then(water_level)
            })
        };
        let half = grid.size / 2;
        for &tile in overrides.keys() {
            // Close the entire half-edge used by the skirt, even when
            // finer art patches preserve only part of it.
            for vertex in cell_vertices(cell_key(tile, half), half) {
                if vertex[0] % grid.size == 0 || vertex[1] % grid.size == 0 {
                    joins.vertices.entry(vertex).or_insert_with(|| {
                        junction_height(vertex, 1, displayed_level).unwrap_or_else(|| {
                            let lo = cell_key(vertex, grid.size);
                            let hi = [2 * vertex[0] - lo[0], 2 * vertex[1] - lo[1]];
                            (level(lo) + level(hi)) * 0.5
                        })
                    });
                }
            }
            for vertex in cell_vertices(tile, 1) {
                if joins.vertices.contains_key(&vertex) {
                    continue;
                }
                if let Some(height) = junction_height(vertex, 1, displayed_level) {
                    joins.vertices.insert(vertex, height);
                }
            }
        }
        joins
    }

    pub(super) fn corners(&self, mut heights: [f64; 4], tile: [i32; 2], size: i32) -> [f64; 4] {
        if !self.vertices.is_empty() {
            for (height, vertex) in heights.iter_mut().zip(cell_vertices(tile, size)) {
                if let Some(&shared) = self.vertices.get(&vertex) {
                    *height = shared;
                }
            }
        }
        heights
    }

    // Both sides use the same midpoint. Interpolate each half independently
    // so finer art patches also follow the line used by the closing triangle.
    pub(super) fn height(
        &self,
        at: [i32; 2],
        tile: [i32; 2],
        grid: CellGrid,
        heights: [f64; 4],
        fallback: f64,
    ) -> f64 {
        if self.vertices.is_empty() {
            return fallback;
        }
        if let Some(&height) = self.vertices.get(&at) {
            return height;
        }
        let size = grid.size;
        let [x, y] = [at[0] - tile[0], at[1] - tile[1]];
        let (a, b, t) = match (x, y) {
            (0, t) => (0, 3, t),
            (t, 0) => (0, 1, t),
            (x, t) if x == size => (1, 2, t),
            (t, y) if y == size => (3, 2, t),
            _ => return fallback,
        };
        let vertices = cell_vertices(tile, size);
        let mid = midpoint(vertices[a], vertices[b]);
        let Some(&center) = self.vertices.get(&mid) else {
            return fallback;
        };
        if t == 0 || t == size {
            return fallback;
        }
        let endpoint = if t < size / 2 { heights[a] } else { heights[b] };
        center + (endpoint - center) * f64::from((2 * t - size).abs()) / f64::from(size)
    }

    pub(super) fn shared_midpoint(&self, tile: [i32; 2], size: i32, edge: Edge) -> Option<f64> {
        let [_, ne, se, sw] = cell_vertices(tile, size);
        if self.vertices.is_empty() {
            return None;
        }
        self.vertices
            .get(&midpoint(
                match edge {
                    Edge::East => ne,
                    Edge::South => sw,
                },
                se,
            ))
            .copied()
    }
}

fn midpoint(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    [a[0].midpoint(b[0]), a[1].midpoint(b[1])]
}

//! Four-connected components of sampled land. Sampling the centre avoids
//! joining archipelagos through cells that contain only a sliver of land.
use super::Terrain;
use aoe_core::{TileCoord, WorldConfig};
use aoe_map::WaterKind;

#[derive(Clone, Debug)]
pub struct LandMasses {
    cells: i32,
    /// Mass id per cell, row-major; 0 is water.
    mass: Vec<u32>,
    main: u32,
    sizes: Vec<usize>,
    stride: i32,
    minimum: usize,
}

impl LandMasses {
    /// Labels the masses of a `cells` x `cells` grid. `None` when nothing is land.
    pub fn from_cells(cells: i32, mut land: impl FnMut(i32, i32) -> bool) -> Option<Self> {
        let side = cells.max(0) as usize;
        let mut mass = vec![0_u32; side * side];
        let mut sizes = vec![0_usize];
        let mut stack = Vec::new();
        for start in 0..side * side {
            let (x, y) = ((start % side) as i32, (start / side) as i32);
            if mass[start] != 0 || !land(x, y) {
                continue;
            }
            let id = sizes.len() as u32;
            sizes.push(0);
            mass[start] = id;
            stack.push((x, y));
            while let Some((x, y)) = stack.pop() {
                sizes[id as usize] += 1;
                for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= cells || ny >= cells {
                        continue;
                    }
                    let at = ny as usize * side + nx as usize;
                    if mass[at] == 0 && land(nx, ny) {
                        mass[at] = id;
                        stack.push((nx, ny));
                    }
                }
            }
        }
        // Largest mass; the lowest id breaks a tie, so the result is deterministic.
        let (main, _) = sizes
            .iter()
            .enumerate()
            .skip(1)
            .max_by_key(|(id, size)| (**size, std::cmp::Reverse(*id)))?;
        Some(Self {
            cells,
            mass,
            main: main as u32,
            minimum: sizes.iter().sum::<usize>().div_ceil(500).max(4),
            sizes,
            stride: 1,
        })
    }

    pub(crate) fn id(&self, tile: TileCoord) -> usize {
        let (x, y) = (
            tile.x.div_euclid(self.stride),
            tile.y.div_euclid(self.stride),
        );
        if x < 0 || y < 0 || x >= self.cells || y >= self.cells {
            return 0;
        }
        self.mass[(y * self.cells + x) as usize] as usize
    }

    pub fn is_main(&self, tile: TileCoord) -> bool {
        self.id(tile) == self.main as usize
    }

    pub fn count(&self) -> usize {
        self.sizes.len() - 1
    }

    /// Require four samples and one fifth of a percent of sampled land.
    /// At 100 seats this is a fifth of a seat's average territory. The floor
    /// keeps single-cell rocks out even on sparse regional maps.
    pub fn eligible(&self, tile: TileCoord) -> bool {
        self.sizes[self.id(tile)] >= self.minimum
    }

    /// One equal-area sample per cell, grouped by component in scan order.
    pub fn regions(&self) -> Vec<Vec<TileCoord>> {
        let mut regions = vec![Vec::new(); self.sizes.len()];
        for (i, &id) in self.mass.iter().enumerate() {
            if self.sizes[id as usize] >= self.minimum {
                let center = |c: i32| c * self.stride + self.stride / 2;
                regions[id as usize].push(TileCoord::new(
                    center(i as i32 % self.cells),
                    center(i as i32 / self.cells),
                ));
            }
        }
        regions.retain(|region| !region.is_empty());
        regions
    }

    pub fn inside_margin(&self, tile: TileCoord, margin: i32) -> bool {
        let end = self.cells * self.stride - margin;
        (margin..end).contains(&tile.x) && (margin..end).contains(&tile.y)
    }

    pub fn stride(&self) -> i32 {
        self.stride
    }
}

impl Terrain {
    /// Bound the survey to 512² points even for the largest packages.
    pub fn land_masses(
        &self,
        config: WorldConfig,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<LandMasses>, aoe_map::EnvironmentPageError> {
        let Self::Map { generator, .. } = self else {
            return Ok(None);
        };
        let side = config.width_tiles.max(config.height_tiles);
        let stride = ((side + 511) / 512).max(8);
        let cells = side / stride;
        let at = |i| i * stride + stride / 2;
        let mut land = Vec::with_capacity((cells * cells) as usize);
        for y in 0..cells {
            for x in 0..cells {
                let water =
                    generator.water_at_with_cancel(TileCoord::new(at(x), at(y)), cancelled)?;
                // Rivers cross continents. Keep their cells connected and
                // let the local search pick a dry bank for the actual site.
                land.push(matches!(water, Some(WaterKind::None | WaterKind::River)));
            }
        }
        let mut masses = LandMasses::from_cells(cells, |x, y| land[(y * cells + x) as usize]);
        if let Some(masses) = &mut masses {
            masses.stride = stride;
        }
        Ok(masses)
    }
}

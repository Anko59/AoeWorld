use super::*;
use crate::{GroundMaterial, WaterKind};

pub(super) const WINDOW: i32 = CHUNK_TILES * 16;
pub(super) const CELL: i32 = CHUNK_TILES / 2;

#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub water: WaterKind,
    pub height: i32,
    pub passable: bool,
    pub level: i16,
    pub relief: u16,
    pub material: GroundMaterial,
    pub resource: Option<(u8, u16)>,
}

impl Surface {
    pub(super) const OPEN_WATER: Self = Self {
        water: WaterKind::Ocean,
        height: 0,
        passable: false,
        level: 0,
        relief: 0,
        material: GroundMaterial::Water,
        resource: None,
    };
}

#[derive(Clone, Copy)]
pub(super) struct Bank {
    pub id: u64,
    pub surface: Surface,
    pub steps: u32,
}

pub(super) struct Window {
    pub side: i32,
    pub origin: TileCoord,
    pub width: i32,
    pub height: i32,
    pub surfaces: Vec<Surface>,
}

impl Window {
    pub fn sample(
        generator: &MapChunkGenerator,
        origin: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, EnvironmentPageError> {
        let side = generator.width_tiles();
        let width = WINDOW.min(side - origin.x);
        let height = WINDOW.min(side - origin.y);
        let mut window = Self {
            side,
            origin,
            width,
            height,
            surfaces: vec![Surface::OPEN_WATER; (width * height) as usize],
        };
        let chunk = CHUNK_TILES;
        for y in (origin.y..origin.y + height).step_by(chunk as usize) {
            for x in (origin.x..origin.x + width).step_by(chunk as usize) {
                let centre = TileCoord::new(x + chunk / 2, y + chunk / 2);
                // Open water has no land resources or land crossings. The
                // terrain's conservative predicate protects narrow islands.
                if generator.open_water_certain_near(centre, chunk / 2, cancelled)? {
                    continue;
                }
                let composed =
                    generator.physical_chunk_with_cancel(x / chunk, y / chunk, cancelled)?;
                for tile in composed.tiles {
                    let at = window.index(tile.tile);
                    let terrain = tile.terrain;
                    let mut corners = terrain.surface.corner_game_height_levels;
                    corners.sort_unstable();
                    window.surfaces[at] = Surface {
                        water: terrain.water,
                        height: terrain.geographic_height_centimeters,
                        passable: terrain.passable,
                        level: terrain.game_height_level,
                        relief: corners[3].abs_diff(corners[0]),
                        material: terrain.material,
                        resource: None,
                    };
                }
                for resource in composed.resources {
                    let node = resource.node;
                    let at = window.index(node.tile);
                    window.surfaces[at].resource = Some((node.kind as u8, node.initial_amount));
                }
            }
        }
        Ok(window)
    }

    pub fn index(&self, at: TileCoord) -> usize {
        ((at.y - self.origin.y) * self.width + at.x - self.origin.x) as usize
    }

    pub fn tile(&self, index: usize) -> TileCoord {
        TileCoord::new(
            self.origin.x + index as i32 % self.width,
            self.origin.y + index as i32 / self.width,
        )
    }

    pub fn inside(&self, at: TileCoord) -> bool {
        (self.origin.x..self.origin.x + self.width).contains(&at.x)
            && (self.origin.y..self.origin.y + self.height).contains(&at.y)
    }

    pub fn coastal(&self, at: TileCoord) -> bool {
        neighbors(at).iter().any(|&next| {
            self.inside(next)
                && matches!(
                    self.surfaces[self.index(next)].water,
                    WaterKind::Ocean | WaterKind::Shallow
                )
        })
    }

    pub fn partition(
        &self,
        generator: &MapChunkGenerator,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<WindowResult, EnvironmentPageError> {
        let partition = drainage::partition(self);
        let provinces = regions::collect(self, &partition, generator, cancelled)?;
        let ids = &partition.ids;
        let steps = paths::distances(self, ids, &provinces);
        let edge = |x, y, dx, dy| {
            let at = TileCoord::new(self.origin.x + x, self.origin.y + y);
            crossings::edge(self, ids, &steps, at, TileCoord::new(dx, dy))
        };
        Ok(WindowResult {
            provinces,
            contacts: crossings::local(self, ids, &steps),
            boundary: [
                (0..self.width).map(|x| edge(x, 0, 0, 1)).collect(),
                (0..self.height).map(|y| edge(0, y, 1, 0)).collect(),
                (0..self.height)
                    .map(|y| edge(self.width - 1, y, -1, 0))
                    .collect(),
                (0..self.width)
                    .map(|x| edge(x, self.height - 1, 0, -1))
                    .collect(),
            ],
        })
    }
}

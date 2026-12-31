//! Ground samples a scene draws from: one flat list, or chunk patches that
//! every camera position shares.
use super::super::*;
use std::{cell::RefCell, rc::Rc};

type Demand = Rc<[(u32, usize)]>;

/// The samples of one chunk. They never change, so the art each density needs
/// is listed once instead of once per camera step.
pub struct GroundPatch {
    tiles: Vec<SceneTerrain>,
    pub(super) uniform_water: Option<u8>,
    min: [f64; 3],
    max: [f64; 3],
    /// Latest art identity and frame list for each density level.
    demand: RefCell<[Option<(u64, Demand)>; 9]>,
}

/// Where a whole patch lies relative to a screen rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coverage {
    Outside,
    Partial,
    Inside,
}

impl GroundPatch {
    pub fn new(tiles: Vec<SceneTerrain>) -> Self {
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for tile in &tiles {
            let [x, y] = tile.position;
            for (axis, value) in [x, y, tile.elevation_meters].into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
        let uniform_water = tiles
            .first()
            .map(|t| t.material)
            .filter(|&m| matches!(m, 5 | 10 | 11) && tiles.iter().all(|t| t.material == m));
        Self {
            uniform_water,
            tiles,
            min,
            max,
            demand: RefCell::default(),
        }
    }

    pub fn tiles(&self) -> &[SceneTerrain] {
        &self.tiles
    }

    pub fn resident_bytes(&self) -> usize {
        self.tiles.capacity() * size_of::<SceneTerrain>()
            + self
                .demand
                .borrow()
                .iter()
                .flatten()
                .map(|(_, frames)| size_of_val(&**frames))
                .sum::<usize>()
    }

    /// Whether any sample position falls between two world corners.
    pub(crate) fn overlaps(&self, min: [f64; 2], max: [f64; 2]) -> bool {
        (0..2).all(|axis| self.min[axis] <= max[axis] && self.max[axis] >= min[axis])
    }

    /// The projection is affine, so the patch's projected corners bound every
    /// sample: a patch inside on all of them holds no sample outside.
    pub(super) fn coverage(&self, camera: Camera, margin: f64) -> Coverage {
        if self.tiles.is_empty() {
            return Coverage::Outside;
        }
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for corner in 0..8_usize {
            let [x, y, z] = std::array::from_fn(|axis| {
                if corner >> axis & 1 == 0 {
                    self.min[axis]
                } else {
                    self.max[axis]
                }
            });
            let point = camera.world_to_screen_at_height([x, y], z);
            for (axis, value) in [point.x, point.y].into_iter().enumerate() {
                low[axis] = low[axis].min(value);
                high[axis] = high[axis].max(value);
            }
        }
        // Rounding may move a sample by a hair past a projected corner.
        const SLACK: f64 = 1e-3;
        let edge = [0, 1].map(|axis| (-margin, camera.viewport[axis] + margin));
        if (0..2).any(|a| high[a] < edge[a].0 - SLACK || low[a] > edge[a].1 + SLACK) {
            Coverage::Outside
        } else if (0..2).all(|a| low[a] >= edge[a].0 + SLACK && high[a] <= edge[a].1 - SLACK) {
            Coverage::Inside
        } else {
            Coverage::Partial
        }
    }

    /// Streamed frames and their padded bytes for the whole patch.
    pub(super) fn demand(
        &self,
        level: u8,
        art: u64,
        list: impl FnOnce(&[SceneTerrain]) -> Vec<(u32, usize)>,
    ) -> Demand {
        let slot = usize::from(level);
        if let Some((key, frames)) = &self.demand.borrow()[slot]
            && *key == art
        {
            return frames.clone();
        }
        let frames: Demand = list(&self.tiles).into();
        self.demand.borrow_mut()[slot] = Some((art, frames.clone()));
        frames
    }
}

#[derive(Clone, Copy)]
pub enum SceneGround<'a> {
    Tiles(&'a [SceneTerrain]),
    Patches(&'a [Rc<GroundPatch>]),
}

impl SceneGround<'_> {
    pub fn is_empty(self) -> bool {
        match self {
            Self::Tiles(tiles) => tiles.is_empty(),
            Self::Patches(patches) => patches.iter().all(|patch| patch.tiles.is_empty()),
        }
    }
}

impl<'a> From<&'a [SceneTerrain]> for SceneGround<'a> {
    fn from(tiles: &'a [SceneTerrain]) -> Self {
        Self::Tiles(tiles)
    }
}

impl<'a, const N: usize> From<&'a [SceneTerrain; N]> for SceneGround<'a> {
    fn from(tiles: &'a [SceneTerrain; N]) -> Self {
        Self::Tiles(tiles)
    }
}

impl<'a> From<&'a Vec<SceneTerrain>> for SceneGround<'a> {
    fn from(tiles: &'a Vec<SceneTerrain>) -> Self {
        Self::Tiles(tiles)
    }
}

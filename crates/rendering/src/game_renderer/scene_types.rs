//! Backend-neutral scene data; no map transport or simulation ownership.
use aoe_core::EntityId;

#[derive(Clone, Copy)]
pub struct SceneCamera {
    pub center: [f64; 2],
    pub zoom: f64,
    pub viewport: [f64; 2],
    pub focus_elevation_meters: f64,
}

#[path = "scene_types/tags.rs"]
mod tags;
pub use tags::SceneUnitKind;
#[path = "scene_types/aliases.rs"]
mod aliases;
#[path = "scene_types/corpse.rs"]
mod corpse;

#[path = "scene_actors.rs"]
mod actors;

#[path = "scene_types/buildings.rs"]
mod buildings;

#[derive(Clone, Copy, PartialEq)]
pub struct SceneUnit {
    pub kind: SceneUnitKind,
    pub id: EntityId,
    pub position: [f64; 2],
    pub visual: SceneUnitVisual,
    /// Unit direction, or construction stage/wall variant for a building.
    pub facing: u8,
    /// Render height; integer game levels stay exact while 16-bit tags fit 32 bytes.
    pub elevation_meters: f32,
}

#[derive(Clone, Copy)]
pub struct SceneTerrain {
    pub position: [f64; 2],
    /// Display material: 0 grass, 1 dry grass, 2 dirt, 3 sand, 4 procedural
    /// rock, 5 water, 6 forest, 7 procedural snow, 8 interim procedural ice,
    /// 9 procedural mud, 10 procedural shallow/shore water. Not recipe identity.
    pub material: u8,
    pub elevation_meters: f64,
    pub surface: SceneTerrainSurface,
    /// None for terrain without landscape metadata (synthetic, non-map scenes);
    /// map chunks always supply an appearance.
    pub appearance: Option<SceneTerrainAppearance>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SceneTerrainAppearance {
    /// Road centre, four arms and four corner links. The next two bits select paving.
    pub road: u16,
    pub canopy_strength: u16,
    pub floor_strength: u16,
    pub palette: u8,
    pub exposure: u8,
    pub height_band: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SceneTerrainSurface {
    pub corner_game_height_levels: [i16; 4],
    pub kind: u8,
    pub triangulation: u8,
    pub water: u8,
}

impl SceneTerrainSurface {
    pub const PLATEAU: u8 = 0;
    pub const RAMP: u8 = 1;
    pub const CLIFF: u8 = 2;
    pub const CLIFF_LEDGE: u8 = 3;

    pub const fn is_cliff(self) -> bool {
        matches!(self.kind, Self::CLIFF | Self::CLIFF_LEDGE)
    }

    pub const fn flat(elevation_meters: f64) -> Self {
        Self {
            corner_game_height_levels: [elevation_meters as i16; 4],
            kind: Self::PLATEAU,
            triangulation: 0,
            water: 0,
        }
    }
}

/// A resource node, or one piece of scenery when `kind` is a scenery kind.
#[derive(Clone, Copy, PartialEq)]
pub struct SceneResource {
    /// 0 cursor only, 1 soft outline, 2 inner glow. Render-only state.
    pub highlight: u8,
    pub id: u64,
    pub position: [f64; 2],
    pub kind: u8,
    pub visual_variant: u8,
    /// Semantic family, never automatic artwork approval. Zero is generic.
    pub visual_family: u8,
    pub elevation_meters: f64,
}

impl SceneResource {
    /// Render-only stages; never gatherable protocol resource kinds.
    pub const CHOPPED_TREE: u8 = 4;
    pub const TREE_STUMP: u8 = 5;
    /// Cliff anchor marker. Faces are terrain geometry, never object billboards.
    pub const CLIFF: u8 = 16;
    /// A loose rock; visual_variant selects its pile and size.
    pub const ROCK: u8 = 17;
    /// `visual_family` of a loose rock that lies on snow.
    pub const SNOWY: u8 = 8;
    /// Low plant or bones standing on its tile; `visual_family` is the map
    /// decoration family code. Never enters resource/depletion or movement state.
    pub const PLANT: u8 = 18;
    /// A mountain; `visual_variant` is the DE piece, 0 to 10, and
    /// `visual_family` its size, 0 the largest to 2, plus 4 if mirrored.
    pub const MOUNTAIN: u8 = 19;
    pub const RALLY_FLAG: u8 = 21;
}

/// Pure visual dressing: never a resource, blocker, gatherable or economy actor.
#[derive(Clone, Copy, PartialEq)]
pub struct SceneDecoration {
    pub position: [f64; 2],
    pub family: u8,
    pub visual_variant: u8,
    pub orientation: u8,
    pub elevation_meters: f64,
}

pub use crate::player::SceneUnitVisual;

impl SceneUnit {
    pub(super) const WOODEN_DECK: u8 = 128;
    /// Deck pieces are baked for slopes in steps of 1/32; the low seven bits
    /// keep that signed step.
    const SLANT_STEPS: i8 = 32;
    /// Bridge direction is already in the piece kind. The high bit picks its
    /// alternate DAT state, leaving the low bits alone.
    pub fn with_bridge_material(mut self, wooden: bool) -> Self {
        self.facing =
            (self.facing & !Self::WOODEN_DECK) | if wooden { Self::WOODEN_DECK } else { 0 };
        self
    }

    /// Put a finished deck piece, or its ghost, on the straight line from bank
    /// to bank and pick the art baked nearest to that line's slope. The piece
    /// never leaves its walkable tile.
    pub fn along_bridge(
        mut self,
        tiles: &[aoe_core::TileCoord],
        index: usize,
        wooden: bool,
    ) -> Self {
        self.facing = 0;
        if let (Some(&first), Some(&last), Some(&tile)) =
            (tiles.first(), tiles.last(), tiles.get(index))
            && first != last
        {
            let delta = [last.x - first.x, last.y - first.y];
            let along_x = delta[0].abs() >= delta[1].abs();
            let major = usize::from(!along_x);
            let slope = f64::from(delta[1 - major]) / f64::from(delta[major]);
            let step = (slope * f64::from(Self::SLANT_STEPS)).round() as i8;
            self.facing = step as u8 & 127;
            let t = index as f64 / (tiles.len() - 1) as f64;
            let cells = [tile.x, tile.y];
            let starts = [first.x, first.y];
            self.position = std::array::from_fn(|axis| {
                let line = f64::from(starts[axis]) + 0.5 + t * f64::from(delta[axis]);
                // Keep exact half-way points inside the walkable tile.
                let cell = f64::from(cells[axis]);
                line.clamp(cell, cell + 1.0 - 1e-8)
            });
        }
        self.with_bridge_material(wooden)
    }

    /// The cell of a part with `angles` of them that holds this deck's slope.
    pub(super) fn slant_cell(self, angles: usize) -> usize {
        let step = ((self.facing << 1) as i8) >> 1;
        if angles == 2 * Self::SLANT_STEPS as usize + 1 {
            (Self::SLANT_STEPS + step.clamp(-Self::SLANT_STEPS, Self::SLANT_STEPS)) as usize
        } else {
            0
        }
    }

    /// Actors use the building-only damage-stage bits for the high animation
    /// bits. The scene stays 32 bytes; colour, selection and ghost bits remain
    /// independent. Apply after owner/selection flags have been constructed.
    pub fn with_actor_frame(mut self, frame: u16) -> Self {
        assert!(frame < 2048, "actor frame exceeds packed scene bound");
        self.facing = frame as u8;
        self.visual = self.visual.with_damage_stage((frame >> 8) as u8);
        self
    }
    pub(crate) fn actor_frame(self) -> u16 {
        u16::from(self.facing) | (u16::from(self.visual.damage_stage()) << 8)
    }
}

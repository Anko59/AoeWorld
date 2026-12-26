//! Composed landscape scene data: physical terrain plus its ecological appearance,
//! resources with visual families and scenery records.
use super::{ResourceNode, Tile};
use aoe_core::TileCoord;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandscapeTile {
    pub tile: TileCoord,
    pub terrain: Tile,
    pub appearance: LandscapeAppearance,
}

/// Coherent descriptor strengths use per-thousand integers, not source evidence.
/// The chunk codec requires equal canopy/floor strengths, each at most 1000;
/// Savanna/Treeless ecology modes require both forest strengths to be zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandscapeAppearance {
    pub canopy_strength: u16,
    pub floor_strength: u16,
    pub palette: EcologicalPalette,
    pub exposure: NativeExposure,
    pub height_band: NativeHeightBand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum EcologicalPalette {
    Temperate,
    Boreal,
    Tropical,
    DryScrub,
    Savanna,
    Treeless,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum NativeExposure {
    Sheltered,
    Open,
    Exposed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum NativeHeightBand {
    Lowland,
    Montane,
    Subalpine,
    Alpine,
    Nival,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandscapeResource {
    pub node: ResourceNode,
    pub visual_family: ResourceVisualFamily,
}

/// Semantic selection only: these names do not approve or promote any art.
/// Trees always carry a specific family; other resources are `Generic`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResourceVisualFamily {
    Generic,
    Broadleaf,
    Conifer,
    DryScrub,
    Tropical,
    ShoreFish,
    DeepFish,
    Spruce,
    SnowPine,
    SnowSpruce,
    Birch,
    AutumnOak,
    SnowOak,
    GreenOak,
    Cypress,
    Olive,
    ItalianPine,
    Acacia,
    Baobab,
    Jungle,
    Bamboo,
    DeadTree,
    Dragon,
}

impl ResourceVisualFamily {
    /// Every species a wood tree may carry, in wire-code order.
    pub const TREES: [Self; 20] = [
        Self::Broadleaf,
        Self::Conifer,
        Self::DryScrub,
        Self::Tropical,
        Self::Spruce,
        Self::SnowPine,
        Self::SnowSpruce,
        Self::Birch,
        Self::AutumnOak,
        Self::SnowOak,
        Self::GreenOak,
        Self::Cypress,
        Self::Olive,
        Self::ItalianPine,
        Self::Acacia,
        Self::Baobab,
        Self::Jungle,
        Self::Bamboo,
        Self::DeadTree,
        Self::Dragon,
    ];

    pub fn is_tree(self) -> bool {
        Self::TREES.contains(&self)
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(usize::from(code)).copied()
    }

    const ALL: [Self; 23] = [
        Self::Generic,
        Self::Broadleaf,
        Self::Conifer,
        Self::DryScrub,
        Self::Tropical,
        Self::ShoreFish,
        Self::DeepFish,
        Self::Spruce,
        Self::SnowPine,
        Self::SnowSpruce,
        Self::Birch,
        Self::AutumnOak,
        Self::SnowOak,
        Self::GreenOak,
        Self::Cypress,
        Self::Olive,
        Self::ItalianPine,
        Self::Acacia,
        Self::Baobab,
        Self::Jungle,
        Self::Bamboo,
        Self::DeadTree,
        Self::Dragon,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DecorationFamily {
    Shrub,
    Grass,
    Stone,
    /// Anchor record of a cliff ledge on its impassable three-by-three cell;
    /// orientation is the downhill screen octant. Rock faces belong to the mesh.
    Cliff,
    DryGrass,
    Flowers,
    Weed,
    Bush,
    Heather,
    Fern,
    JunglePlant,
    RainforestPlant,
    Underbrush,
    JungleUnderbrush,
    Cactus,
    DeadPlant,
    /// Bleached animal bones on dry ground.
    Bones,
    /// A mountain on its summit tile, blocking five by five tiles. `variant`
    /// is the drawn piece, from green hills to full snow.
    Mountain,
    /// A loose rock pile on snow, blocking like `Stone`.
    SnowStone,
}

impl DecorationFamily {
    const ALL: [Self; 19] = [
        Self::Shrub,
        Self::Grass,
        Self::Stone,
        Self::Cliff,
        Self::DryGrass,
        Self::Flowers,
        Self::Weed,
        Self::Bush,
        Self::Heather,
        Self::Fern,
        Self::JunglePlant,
        Self::RainforestPlant,
        Self::Underbrush,
        Self::JungleUnderbrush,
        Self::Cactus,
        Self::DeadPlant,
        Self::Bones,
        Self::Mountain,
        Self::SnowStone,
    ];

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(usize::from(code)).copied()
    }
}

/// Visual dressing with no resource identity or amount. Stone, cliff and
/// mountain art marks footprints in the composed terrain. Orientation is in 0..=7.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandscapeDecoration {
    pub tile: TileCoord,
    pub family: DecorationFamily,
    pub variant: u8,
    pub orientation: u8,
}

/// Extensions live with their objects, avoiding parallel-array length contracts.
/// Explicit coordinates represent partial/sparse chunks in strict row-major
/// order. The codec allows one resource and one decoration per present tile
/// cell, including their overlap.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandscapeChunk {
    pub x: i32,
    pub y: i32,
    pub tiles: Vec<LandscapeTile>,
    pub resources: Vec<LandscapeResource>,
    pub decorations: Vec<LandscapeDecoration>,
}

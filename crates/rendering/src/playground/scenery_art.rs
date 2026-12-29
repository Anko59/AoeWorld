use super::GameFrame;
use crate::TerrainTopology;

/// Optional nonblocking scenery; an empty group means the pack has no such art.
#[derive(Default)]
pub struct SceneryArt {
    /// Worn paving for a Feudal realm.
    pub worn_road: (Vec<GameFrame>, Option<TerrainTopology>),
    /// Native bare furrows under a Farm that is still being seeded.
    pub farm_seedbed: (Vec<GameFrame>, Option<TerrainTopology>),
    /// Native DAT gather-point flag (ten cells).
    pub rally_flags: Vec<GameFrame>,
    /// Raw 25-slot cliff-face group; only the reviewed slots are drawn.
    pub cliff_faces: Vec<GameFrame>,
    /// The same slots for walls under snow and under sand; empty without them.
    pub cliff_grounds: [Vec<GameFrame>; 2],
    /// Grey rock piles drawn as loose rocks.
    pub rocks: Vec<GameFrame>,
    /// Native scrub prefix; only the three low succulent forms are selected.
    pub shrubs: Vec<GameFrame>,
    pub snags: Vec<GameFrame>,
    pub stumps: Vec<GameFrame>,
    /// Fallen mossy wood.
    pub logs: Vec<GameFrame>,
}

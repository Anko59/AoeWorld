use super::{Deserialize, Serialize, WorldSnapshot};
use crate::gameplay_match::history::SavedHistory;

/// Save envelope with civilisation rules, imported roster effects, native
/// projectiles, territorial offices, allied flares, match history, match
/// statistics and a sealed journal cursor.
pub const SAVE_VERSION: u16 = 52;
#[derive(Serialize, Deserialize)]
pub(super) struct SaveSeat {
    pub(super) primary_unit_id: u32,
    pub(super) human: bool,
    pub(super) name: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SaveFile {
    pub(super) version: u16,
    pub(super) seats: Vec<SaveSeat>,
    pub(super) world: WorldSnapshot,
    pub(super) history: Option<SavedHistory>,
}

/// Decode the leading version before reading the version-specific body.
#[derive(Deserialize)]
pub(super) struct SaveVersion {
    pub(super) version: u16,
}

/// The listing card of one save.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct SaveCard {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) saved_at: u64,
    pub(crate) tick: u64,
    pub(crate) game_seconds: u64,
    pub(crate) map_hash: String,
    pub(crate) opponents: usize,
    pub(crate) units: usize,
    pub(crate) buildings: usize,
    pub(crate) bytes: u64,
    /// Milliseconds the snapshot, encoding and write took.
    pub(crate) save_ms: u64,
}

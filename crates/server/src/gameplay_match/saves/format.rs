use super::{Deserialize, Serialize, WorldSnapshot};
use crate::gameplay_match::history::SavedHistory;

/// Save envelope with civilisation rules, imported roster effects, native
/// projectiles, territorial offices, Navy orders, allied flares, recent chat,
/// Allied Victory,
/// match history, match statistics and a sealed journal cursor.
pub const SAVE_VERSION: u16 = 62;
#[derive(Serialize, Deserialize)]
pub struct SaveSeat {
    pub(super) primary_unit_id: u32,
    pub human: bool,
    pub(super) name: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u16,
    pub seats: Vec<SaveSeat>,
    pub world: WorldSnapshot,
    pub(super) history: Option<SavedHistory>,
}

/// Decode the leading version before reading the version-specific body.
#[derive(Deserialize)]
pub(super) struct SaveVersion {
    pub(super) version: u16,
}

/// The listing card of one save.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SaveCard {
    pub id: String,
    pub name: String,
    pub saved_at: u64,
    pub tick: u64,
    pub game_seconds: u64,
    pub map_hash: String,
    pub opponents: usize,
    pub units: usize,
    pub buildings: usize,
    pub bytes: u64,
    /// Milliseconds the snapshot, encoding and write took.
    pub save_ms: u64,
    /// The AI chosen for each AI seat, in seat order; absent when none was given one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai: Vec<Option<String>>,
}

#[cfg(feature = "save-upgrade")]
impl SaveFile {
    pub fn saved_history(&self) -> impl Serialize + '_ {
        &self.history
    }
}

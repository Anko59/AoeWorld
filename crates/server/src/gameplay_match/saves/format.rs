use super::{Deserialize, Serialize, WorldSnapshot};
use crate::gameplay::Slot;
use crate::gameplay_match::history::SavedHistory;
use aoe_core::PlayerId;
use std::collections::BTreeMap;

/// Save envelope with civilisation rules, imported roster effects, native
/// projectiles, territorial offices, Navy orders, allied flares, recent chat,
/// Allied Victory,
/// match history, match statistics and a sealed journal cursor.
pub const SAVE_VERSION: u16 = 62;
#[derive(Serialize, Deserialize)]
pub struct SaveSeat {
    pub(super) primary_unit_id: u32,
    pub human: bool,
    pub(in crate::gameplay_match) name: Option<String>,
}

/// The seats of a save, which has no numbers for them: the first is player 0, the next player 1. A
/// match laid from a list seats no player who had fallen by then; an empty seat keeps the place.
pub(super) fn seats(slots: &[Slot], names: &BTreeMap<PlayerId, String>) -> Vec<SaveSeat> {
    let last = slots.iter().map(|slot| slot.player.0).max();
    let players = 0..last.map_or(0, |last| last + 1);
    let seat = |id| {
        let slot = slots.iter().find(|slot| slot.player == PlayerId(id));
        SaveSeat {
            primary_unit_id: slot.map_or(u32::MAX, |slot| slot.primary_unit_id.0),
            human: slot.is_some_and(|slot| slot.human),
            name: names.get(&PlayerId(id)).cloned(),
        }
    };
    players.map(seat).collect()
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
    /// Set when the save leaves the rules out: who played which civilisation of which
    /// catalogue. A server's own player saves keep their rules and have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civilisations: Option<aoe_simulation::CivilisationRefs>,
}

#[cfg(feature = "save-upgrade")]
impl SaveFile {
    pub fn saved_history(&self) -> impl Serialize + '_ {
        &self.history
    }
}

//! Typed, match-local diplomatic requests and their outcomes.
mod deals;
pub use deals::*;

use crate::{DiplomaticStance, PlayerId, TileCoord};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResourceKind {
    Food,
    Wood,
    Gold,
    Stone,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DiplomacyNotice {
    Challenge,
    AllianceOffered,
    StanceChanged(DiplomaticStance),
    TributeSent { resource: ResourceKind, amount: u32 },
    Deal { offer: u32, outcome: DealOutcome },
}

impl DiplomacyNotice {
    fn valid(self) -> bool {
        !matches!(
            self,
            Self::TributeSent { amount: 0, .. } | Self::Deal { offer: 0, .. }
        )
    }
}

/// Visible only to the realm's own player. The deadline runs on its game
/// clock, so clients can count down without receiving a new frame each tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CrownState {
    Seated {
        king: crate::EntityId,
        capital: crate::EntityId,
    },
    Away {
        king: crate::EntityId,
        exile_at: u64,
    },
}

/// A combat outcome. Only the server can put one in the two realms' logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConquestKind {
    SeatCaptured,
    ManagerKilled,
    KingKilled,
    KingdomTaken,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConquestEvent {
    /// Game time at REFERENCE_HZ, including across saves and rate changes.
    pub tick: u64,
    pub kind: ConquestKind,
    pub winner: PlayerId,
    pub loser: PlayerId,
    pub entity: crate::EntityId,
    /// Administrative evidence. The two-party log never reveals a hidden attacker.
    pub attacker: Option<crate::EntityId>,
    pub at: TileCoord,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DiplomacyMessage {
    RequestStance(DiplomaticStance),
    RequestTribute { resource: ResourceKind, amount: u32 },
    AttackPlayer(PlayerId),
    Defend(TileCoord),
    Reply { request: u64, accepted: bool },
    Conquest(ConquestEvent),
    Notice(DiplomacyNotice),
    HoldOffensive,
}

impl DiplomacyMessage {
    pub fn valid_entry(self) -> bool {
        match self {
            Self::Conquest(event) => {
                event.winner != event.loser && event.at.x >= 0 && event.at.y >= 0
            }
            Self::Notice(notice) => notice.valid(),
            _ => self.valid_request(),
        }
    }

    pub fn replyable(self) -> bool {
        matches!(
            self,
            Self::RequestStance(_)
                | Self::RequestTribute { .. }
                | Self::AttackPlayer(_)
                | Self::Defend(_)
                | Self::HoldOffensive
        )
    }

    pub fn valid_request(self) -> bool {
        match self {
            Self::RequestTribute { amount, .. } => amount > 0,
            Self::Defend(at) => at.x >= 0 && at.y >= 0,
            Self::Reply { request, .. } => request > 0,
            Self::Conquest(_) => false,
            Self::Notice(notice) => notice == DiplomacyNotice::Challenge,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiplomacyEntry {
    pub id: u64,
    pub from: PlayerId,
    pub to: PlayerId,
    pub message: DiplomacyMessage,
}

impl DiplomacyEntry {
    pub fn valid_message(self) -> bool {
        self.message.valid_entry()
            && match self.message {
                DiplomacyMessage::Conquest(event) => {
                    self.from == event.loser && self.to == event.winner && event.attacker.is_none()
                }
                _ => true,
            }
    }
}

// Retain a same-tick burst even when several dozen opposing seats issue an
// event together. Recipients are selected by AI relevance before admission.
pub const MAX_DIPLOMACY_LOG: usize = 512;

/// The recent messages a seat can read after subscribing or loading a save.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DiplomacyLog(Vec<DiplomacyEntry>);

impl DiplomacyLog {
    pub fn entries(&self) -> &[DiplomacyEntry] {
        &self.0
    }

    pub fn is_bounded(&self) -> bool {
        self.0.len() <= MAX_DIPLOMACY_LOG
    }

    pub fn push(&mut self, entry: DiplomacyEntry) {
        if self.0.len() == MAX_DIPLOMACY_LOG {
            self.0.remove(0);
        }
        self.0.push(entry);
    }
}

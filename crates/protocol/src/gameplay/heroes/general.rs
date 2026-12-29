//! What the owner of a General sees of him and his squads.
pub use aoe_core::Crossing;
use aoe_core::EntityId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GeneralState {
    Idle,
    Marching,
    Fighting,
    Retreating,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GeneralStatus {
    pub army_size: u16,
    pub state: GeneralState,
    /// The Train button is active: the General is buying recruits.
    pub training: bool,
    /// Recruits queued in production buildings but not yet in the army.
    pub queued: u16,
    /// Unit-mix sliders, 0..=100 per role (infantry, archers, cavalry, siege, scouts).
    pub mix: [u8; 5],
    /// Soldiers of each role in the army.
    pub counts: [u16; 5],
    /// Ten that fight and the one of his Engineers.
    pub squads: [Option<SquadStatus>; 11],
    /// The water ahead of his army and what is done about it.
    pub crossing: Option<Crossing>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SquadKind {
    Infantry,
    Archers,
    Cavalry,
    Siege,
    Engineers,
}

impl SquadKind {
    pub const fn capacity(self) -> u8 {
        [20, 15, 10, 5, 10][self as usize]
    }
    pub const fn for_class(class: aoe_core::UnitClass) -> Option<Self> {
        match class.squad() {
            Some(0) => Some(Self::Infantry),
            Some(1) => Some(Self::Archers),
            Some(2) => Some(Self::Cavalry),
            Some(3) => Some(Self::Siege),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SquadStatus {
    pub leader: EntityId,
    pub kind: SquadKind,
    pub size: u8,
    pub state: GeneralState,
}

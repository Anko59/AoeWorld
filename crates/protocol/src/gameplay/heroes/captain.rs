//! What the owner of a Captain sees of him and his companies.
pub use aoe_core::Crossing;
use aoe_core::EntityId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CaptainState {
    Idle,
    Marching,
    Fighting,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CaptainStatus {
    pub army_size: u16,
    pub state: CaptainState,
    /// The Train button is active: the Captain is buying recruits.
    pub training: bool,
    /// Recruits queued in production buildings but not yet in the army.
    pub queued: u16,
    /// Unit-mix sliders, 0..=100 per role (infantry, archers, cavalry, siege, scouts).
    pub mix: [u8; 5],
    /// Soldiers of each role in the army.
    pub counts: [u16; 5],
    /// Ten that fight and the one of his Engineers.
    pub companies: [Option<CompanyStatus>; 11],
    /// The water ahead of his army and what is done about it.
    pub crossing: Option<Crossing>,
}

pub use aoe_core::CompanyKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CompanyStatus {
    pub leader: EntityId,
    pub kind: CompanyKind,
    pub size: u8,
    pub state: CaptainState,
}

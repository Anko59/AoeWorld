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
    /// All assigned members, including the Engineer.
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
    /// Ten fighting companies and one Engineer.
    pub companies: [Option<CompanyStatus>; 11],
    /// The water ahead of his army and what is done about it.
    pub crossing: Option<Crossing>,
}

impl CaptainStatus {
    pub fn soldiers(&self) -> u16 {
        let engineer = self
            .companies
            .iter()
            .flatten()
            .any(|c| c.kind == CompanyKind::Engineers);
        self.army_size.saturating_sub(u16::from(engineer))
    }
}

pub use aoe_core::CompanyKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CompanyStatus {
    pub leader: EntityId,
    pub kind: CompanyKind,
    pub size: u8,
    pub state: CaptainState,
}

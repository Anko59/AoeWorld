//! A General directs up to ten armies. The recruitment target survives a new march.
use crate::{EntityId, PlayerId, WorldPosition};
use serde::{Deserialize, Serialize};

pub const GENERAL_ARMIES: usize = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GeneralOrder {
    Move(WorldPosition),
    Defeat(PlayerId),
    Form { captains: u8, gather: WorldPosition },
}

/// The same places hold living Captains and prepaid commissions.
pub const fn general_roster_fits(living: usize, queued: usize) -> bool {
    living.saturating_add(queued) <= GENERAL_ARMIES
}

impl GeneralOrder {
    pub fn destination(self) -> Option<WorldPosition> {
        match self {
            Self::Move(at) | Self::Form { gather: at, .. } => Some(at),
            Self::Defeat(_) => None,
        }
    }

    pub fn valid_for(self, player: PlayerId) -> bool {
        match self {
            Self::Form { captains, .. } => general_roster_fits(usize::from(captains), 0),
            Self::Defeat(target) => target != player,
            Self::Move(_) => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArmyState {
    Idle,
    Marching,
    Fighting,
    Joining,
    PlayerOrder,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GeneralArmy {
    pub captain: EntityId,
    pub soldiers: u16,
    pub state: ArmyState,
    pub engineer: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GeneralStatus {
    pub order: Option<GeneralOrder>,
    pub wanted: u8,
    pub queued: u8,
    /// Paid Castle orders released by a lower target, still available until delivery.
    pub released: u8,
    pub armies: [Option<GeneralArmy>; GENERAL_ARMIES],
}

//! What the owner of a General sees of him and his squads.
use super::UnitKind;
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
    pub squads: [Option<SquadStatus>; 10],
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
    pub const fn for_unit(kind: UnitKind) -> Option<Self> {
        use UnitKind::*;
        Some(match kind {
            Militia | ManAtArms | LongSwordsman | Spearman | Pikeman | TwoHandedSwordsman
            | Champion | Halberdier => Self::Infantry,
            Archer | Crossbowman | Arbalester | Skirmisher | EliteSkirmisher | HandCannoneer
            | CavalryArcher | HeavyCavalryArcher => Self::Archers,
            Knight | Cavalier | Paladin | Scout | LightCavalry | Hussar | CamelRider
            | HeavyCamelRider => Self::Cavalry,
            Mangonel | Onager | SiegeOnager | BatteringRam | CappedRam | SiegeRam | Scorpion
            | HeavyScorpion | BombardCannon | Trebuchet | TrebuchetUnpacked | Petard => Self::Siege,
            Engineer => Self::Engineers,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SquadStatus {
    pub leader: EntityId,
    pub kind: SquadKind,
    pub size: u8,
    pub state: GeneralState,
}

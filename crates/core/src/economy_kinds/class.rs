//! Gameplay grouping of object classes. One classifier for command validation,
//! squad composition, statistics and both clients.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitClass {
    Infantry,
    Ranged,
    Cavalry,
    Siege,
    Scout,
    Villager,
    Monk,
    Ship,
    Trade,
    Officer,
    Other,
}

impl UnitClass {
    /// The five General sliders, in order. Scouts ride in cavalry squads.
    pub const fn soldier_role(self) -> Option<usize> {
        match self {
            Self::Infantry => Some(0),
            Self::Ranged => Some(1),
            Self::Cavalry => Some(2),
            Self::Siege => Some(3),
            Self::Scout => Some(4),
            _ => None,
        }
    }

    pub const fn squad(self) -> Option<usize> {
        match self {
            Self::Scout => Some(2),
            _ => self.soldier_role(),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/class.rs"));

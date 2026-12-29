//! Gameplay grouping of object classes. One classifier for command validation,
//! company composition, statistics and both clients.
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
    /// The five Captain sliders, in order. Scouts ride in cavalry companies.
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

    pub const fn company(self) -> Option<usize> {
        match self {
            Self::Scout => Some(2),
            _ => self.soldier_role(),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/class.rs"));

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CompanyKind {
    Infantry,
    Archers,
    Cavalry,
    Siege,
    Engineers,
}

impl CompanyKind {
    /// The Captain's ten fighting companies and a separate Engineer crew.
    pub const fn roster_fits(fighting: usize, crews: usize) -> bool {
        fighting <= 10 && crews <= 1
    }

    pub const fn capacity(self) -> u8 {
        [20, 15, 10, 5, 10][self as usize]
    }
    pub const fn for_class(class: UnitClass) -> Option<Self> {
        match class.company() {
            Some(0) => Some(Self::Infantry),
            Some(1) => Some(Self::Archers),
            Some(2) => Some(Self::Cavalry),
            Some(3) => Some(Self::Siege),
            _ => None,
        }
    }
}

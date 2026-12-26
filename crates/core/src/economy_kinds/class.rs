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
    Other,
}

impl UnitClass {
    pub const fn from_dat(class: i16) -> Self {
        match class {
            6 => Self::Infantry,
            0 | 23 | 36 | 44 => Self::Ranged,
            12 => Self::Cavalry,
            13 | 35 | 51 | 54 | 55 => Self::Siege,
            47 => Self::Scout,
            4 => Self::Villager,
            18 => Self::Monk,
            2 | 20..=22 => Self::Ship,
            _ => Self::Other,
        }
    }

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

    pub const fn label(self) -> &'static str {
        match self {
            Self::Infantry => "Infantry",
            Self::Ranged => "Ranged",
            Self::Cavalry | Self::Scout => "Cavalry",
            Self::Siege => "Siege",
            Self::Villager => "Villagers",
            Self::Monk => "Monks",
            Self::Ship => "Ships",
            Self::Other => "Other",
        }
    }
}

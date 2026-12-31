use super::super::{BuildingKind, Stockpile};

/// The player's age, used by building and technology requirements.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[repr(u8)]
pub enum Age {
    #[default]
    Dark,
    Feudal,
    Castle,
    Imperial,
}

/// Bit set of researched technologies: bit `tech as u8`. 128 bits hold the
/// whole generic tree; a test pins that every `Tech` fits.
pub type TechMask = u128;

aoe_core::define_technology_kinds!();

impl Tech {
    pub(crate) fn advances_to(self) -> Option<Age> {
        match self {
            Self::FeudalAge => Some(Age::Feudal),
            Self::CastleAge => Some(Age::Castle),
            Self::ImperialAge => Some(Age::Imperial),
            _ => None,
        }
    }
}

/// Economic outcomes compose with age, ability and object changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TechEffect {
    /// All changes are carried by the seat's effect and replacement tables.
    Catalogue,
    VillagerEconomy {
        rates: [u32; 8],
        construction: u32,
        fishing: u32,
        fish_carry: u16,
        commission: Option<u16>,
        tribute: Option<u16>,
        food: u16,
        carry: u16,
        capacity_permyriad: u32,
        speed_percent: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TechRequirement {
    None,
    Age(Age),
    Technology(Tech),
    /// At least `count` distinct kinds from `kinds`, each completed at least once.
    BuildingKinds {
        count: usize,
        kinds: &'static [BuildingKind],
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TechRules {
    pub spies_service: bool,
    pub age: Age,
    pub tech: Tech,
    /// The kind of building whose queue researches it.
    pub building: BuildingKind,
    pub cost: Stockpile,
    pub seconds: u32,
    pub requires: TechRequirement,
    pub effect: TechEffect,
}

impl TechRules {
    pub(crate) fn baseline(
        self,
        profile: Option<&crate::civilisation::CivilisationRules>,
    ) -> crate::civilisation::ResearchBaseline {
        crate::civilisation::ResearchBaseline {
            cost: self.cost,
            seconds: self.seconds,
            requirement: profile
                .and_then(|r| r.tech(self.tech))
                .and_then(|r| r.requirement),
        }
    }
}

/// Dark Age buildings that count towards the Feudal Age. Houses, walls and
/// outposts do not. Docks count alongside the other economic buildings.
pub const FEUDAL_BUILDINGS: &[BuildingKind] = &[
    BuildingKind::Dock,
    BuildingKind::Barracks,
    BuildingKind::Mill,
    BuildingKind::LumberCamp,
    BuildingKind::MiningCamp,
];

pub const CASTLE_BUILDINGS: &[BuildingKind] = &[
    BuildingKind::ArcheryRange,
    BuildingKind::Stable,
    BuildingKind::Blacksmith,
    BuildingKind::Market,
];
pub const IMPERIAL_BUILDINGS: &[BuildingKind] = &[
    BuildingKind::Castle,
    BuildingKind::University,
    BuildingKind::Monastery,
    BuildingKind::SiegeWorkshop,
];

/// Standard command codes index the public catalogue in wire order.
pub static TECH_RULES: std::sync::LazyLock<Vec<TechRules>> =
    std::sync::LazyLock::new(crate::civilisations::standard_cards);

impl Tech {
    pub const fn bit(self) -> TechMask {
        1 << self as u8
    }
}

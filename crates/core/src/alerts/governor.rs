//! What a seated Governor means to do next and cannot. The owner reads it on the Governor's
//! board and in the messages, so nothing stops without a reason the owner can see.
use crate::ResourceKind;
use serde::{Deserialize, Serialize};

/// The Governor's own work, in the order its board lists it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum GovernorWork {
    Steward,
    TownCenter,
    Vassal,
    Outpost,
}

/// Why a piece of that work waits.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GovernorStop {
    /// The treasury holds less of this than the work costs.
    Short(ResourceKind),
    /// The treasury holds enough, but it is set aside for bills that come first.
    Kept(ResourceKind),
    /// An age, a technology or a building is missing.
    Locked,
    Population,
    QueueFull,
    NoTownCenter,
    NoCastle,
    Unexplored,
    NoGround,
    NoBuilder,
    Danger,
    /// Something stands on the foundation.
    Obstructed,
}

/// One entry for each `GovernorWork`; `None` where nothing waits.
pub type GovernorStops = [Option<GovernorStop>; 4];

impl GovernorWork {
    pub const ALL: [Self; 4] = [Self::Steward, Self::TownCenter, Self::Vassal, Self::Outpost];

    pub const fn task(self) -> &'static str {
        match self {
            Self::Steward => "train a Steward",
            Self::TownCenter => "build a Town Center",
            Self::Vassal => "train a Vassal",
            Self::Outpost => "build an Outpost",
        }
    }
}

const fn name(resource: ResourceKind) -> &'static str {
    match resource {
        ResourceKind::Food => "food",
        ResourceKind::Wood => "wood",
        ResourceKind::Gold => "gold",
        ResourceKind::Stone => "stone",
    }
}

impl std::fmt::Display for GovernorStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Short(kind) => return write!(f, "not enough {}", name(*kind)),
            Self::Kept(kind) => {
                return write!(
                    f,
                    "the {} is set aside for the reserve or earlier orders",
                    name(*kind)
                );
            }
            Self::Locked => "a later age or another building is needed first",
            Self::Population => "the population limit is reached, houses are needed",
            Self::QueueFull => "the building that trains one is full",
            Self::NoTownCenter => "no finished Town Center is free for one",
            Self::NoCastle => "no finished Castle is free for one",
            Self::Unexplored => "the rest of the province is unexplored",
            Self::NoGround => "no free ground has been found",
            Self::NoBuilder => "no villager can reach the site",
            Self::Danger => "enemies are near the site",
            Self::Obstructed => "something stands on the foundation",
        })
    }
}

/// One line for each piece of work that waits, as the board shows it.
pub fn governor_waits(stops: &GovernorStops) -> impl Iterator<Item = String> + '_ {
    let waits = GovernorWork::ALL.into_iter().zip(stops);
    waits.filter_map(|(work, stop)| Some(format!("Cannot {}: {}", work.task(), (*stop)?)))
}

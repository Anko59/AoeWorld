use serde::{Deserialize, Serialize};

aoe_core::define_unit_kinds!();
aoe_core::define_building_kinds!();
impl BuildingKind {
    pub const fn is_tower(self) -> bool {
        matches!(self, Self::WatchTower | Self::GuardTower | Self::Keep)
    }
    pub const fn side(self) -> i32 {
        match self.fixed_side() {
            Some(n) => n,
            None => 1,
        }
    }
    /// Only the seat knows the dimensions of some structures.
    pub(super) const fn fixed_side(self) -> Option<i32> {
        Some(match self {
            Self::Wonder | Self::Farm => 5,
            Self::TownCenter
            | Self::Market
            | Self::PalisadeGate
            | Self::StoneGate
            | Self::Castle
            | Self::University
            | Self::SiegeWorkshop => 4,
            Self::House | Self::LumberCamp | Self::MiningCamp | Self::Mill | Self::FishTrap => 2,
            Self::Barracks
            | Self::Dock
            | Self::ArcheryRange
            | Self::Stable
            | Self::Blacksmith
            | Self::Monastery => 3,
            Self::PalisadeWall
            | Self::StoneWall
            | Self::Outpost
            | Self::WatchTower
            | Self::GuardTower
            | Self::Keep
            | Self::Bridge
            | Self::Road => 1,
            _ => return None,
        })
    }
    /// A one-tile wall segment, laid by dragging a line.
    pub const fn is_wall(self) -> bool {
        matches!(self, Self::PalisadeWall | Self::StoneWall)
    }
    pub const fn is_line(self) -> bool {
        self.is_wall() || matches!(self, Self::Road)
    }
    pub const fn is_gate(self) -> bool {
        matches!(self, Self::PalisadeGate | Self::StoneGate)
    }
    pub const fn depth(self) -> i32 {
        if matches!(self, Self::PalisadeGate | Self::StoneGate) {
            1
        } else {
            self.side()
        }
    }
}
/// The player's age; Feudal gates buildings and economy research.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Age {
    Dark,
    Feudal,
    Castle,
    Imperial,
}
/// Bit set of researched technologies: bit `tech as u8`.
pub type TechMask = u128;
aoe_core::define_technology_kinds!();
impl Tech {
    pub const fn bit(self) -> TechMask {
        1 << self as u8
    }
}

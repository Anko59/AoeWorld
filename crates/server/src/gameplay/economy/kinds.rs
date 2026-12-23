use super::*;

// Both representations expand the same discriminant lists in aoe-core.
pub(in crate::gameplay) fn native_kind(kind: UnitKind) -> aoe_simulation::UnitKind {
    aoe_simulation::UnitKind::from_code(kind as u16).unwrap_or(aoe_simulation::UnitKind::Villager)
}

pub(in crate::gameplay) fn native_tech(tech: Tech) -> aoe_simulation::Tech {
    aoe_simulation::Tech::from_code(tech as u8).unwrap_or(aoe_simulation::Tech::Loom)
}

pub(super) fn wire_market_prices(
    prices: aoe_simulation::MarketPrices,
) -> aoe_protocol::MarketPrices {
    aoe_protocol::MarketPrices {
        wood: prices.wood,
        food: prices.food,
        stone: prices.stone,
    }
}

pub(super) fn wire_tech(tech: aoe_simulation::Tech) -> Tech {
    Tech::from_code(tech as u8).unwrap_or(Tech::Loom)
}

pub(in crate::gameplay) fn native_building(kind: BuildingKind) -> aoe_simulation::BuildingKind {
    aoe_simulation::BuildingKind::from_code(kind as u8)
        .unwrap_or(aoe_simulation::BuildingKind::TownCenter)
}

pub(super) fn wire_building(kind: aoe_simulation::BuildingKind) -> BuildingKind {
    BuildingKind::from_code(kind as u8).unwrap_or(BuildingKind::TownCenter)
}

pub(in crate::gameplay) fn wire_kind(kind: aoe_simulation::UnitKind) -> UnitKind {
    UnitKind::from_code(kind as u16).unwrap_or(UnitKind::Villager)
}

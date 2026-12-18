use super::{BuildingKind, ConstructionState, GameplayBuildingState};
impl super::UnitKind {
    pub const fn is_naval(self) -> bool {
        self.is_imported_naval()
            || matches!(
                self,
                Self::FishingShip
                    | Self::Galley
                    | Self::FireShip
                    | Self::DemolitionShip
                    | Self::TransportShip
                    | Self::WarGalley
                    | Self::TradeCog
                    | Self::FireGalley
                    | Self::FastFireShip
                    | Self::DemolitionRaft
                    | Self::HeavyDemolitionShip
                    | Self::Galleon
                    | Self::CannonGalleon
                    | Self::EliteCannonGalleon
                    | Self::Hulk
                    | Self::WarHulk
                    | Self::Carrack
                    | Self::CatapultGalleon
            )
    }
    pub const fn is_trader(self) -> bool {
        matches!(self, Self::TradeCart | Self::TradeCog)
    }
}
pub(super) fn valid_auto_scout(unit: &super::UnitState) -> bool {
    !unit.auto_scout || (unit.hp > 0 && unit.can_auto_scout)
}

pub(super) fn valid_reseeds(building: &GameplayBuildingState) -> bool {
    building.farm_reseeds <= 99
        && (building.farm_reseeds == 0
            || (building.kind == BuildingKind::Mill
                && building.construction == ConstructionState::Complete))
}

use super::{BuildingKind, ConstructionState, GameplayBuildingState};
impl super::UnitKind {
    pub const fn is_trader(self) -> bool {
        matches!(self, Self::TradeCart | Self::TradeCog)
    }
    /// Workers, traders and managers: men who never count as part of an army.
    pub const fn is_civilian(self) -> bool {
        self.is_trader()
            || matches!(
                self,
                Self::Villager
                    | Self::Vassal
                    | Self::Steward
                    | Self::Governor
                    | Self::Abbot
                    | Self::Ranger
                    | Self::Admiral
                    | Self::Merchant
                    | Self::King
                    | Self::Pioneer
                    | Self::Chancellor
                    | Self::Marshal
                    | Self::HighAdmiral
                    | Self::Spymaster
                    | Self::HighChaplain
                    | Self::MasterOfCoin
                    | Self::Engineer
                    | Self::FishingShip
            )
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

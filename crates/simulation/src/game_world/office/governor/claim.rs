//! One Governor per province: seated, queued or walking to its seat.
use super::*;

impl GameWorld {
    /// Why a Governor may not be trained at `building`.
    pub(in crate::game_world) fn governor_trainable(
        &self,
        player: PlayerId,
        building: &GameBuilding,
    ) -> Result<(), EconomyError> {
        let province = self
            .economy
            .provinces
            .at(building.footprint.min)
            .ok_or(EconomyError::WrongUnitKind)?;
        if self.province_claimed(player, province, None) {
            return Err(EconomyError::GovernorExists);
        }
        Ok(())
    }

    /// Whether a realm's province already has a Governor other than `except`: one
    /// seated, one queued at any Town Center or Castle of the province, or one
    /// walking to a building of the province to take its seat.
    pub(in crate::game_world) fn province_claimed(
        &self,
        player: PlayerId,
        province: u64,
        except: Option<EntityId>,
    ) -> bool {
        let inside =
            |b: &GameBuilding| self.economy.provinces.at(b.footprint.min) == Some(province);
        if self
            .province_governor(player, province)
            .is_some_and(|sitting| Some(sitting) != except)
        {
            return true;
        }
        let queued = [BuildingKind::TownCenter, BuildingKind::Castle]
            .into_iter()
            .flat_map(|kind| self.player_buildings_of(player, kind))
            .any(|b| inside(&b) && b.queued_units().any(|kind| kind == UnitKind::Governor));
        queued
            || self
                .economy
                .garrison_orders
                .iter()
                .filter(|&(&unit, _)| Some(unit) != except)
                .any(|(&unit, &building)| {
                    self.unit(unit)
                        .is_some_and(|u| u.kind == UnitKind::Governor && u.player == player)
                        && self.building(building).is_some_and(|b| inside(&b))
                })
    }
}

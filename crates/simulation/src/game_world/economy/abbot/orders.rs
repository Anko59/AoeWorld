//! A player's orders to an Abbot. Each replaces its intent and is held by the King: nothing
//! else replaces it until the player releases it or it is done (the General it follows is gone).
use super::{AbbotGoal, distance};
use crate::{BuildingKind, EconomyError, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord};

/// How near a town's building the named place must lie.
const TOWN_TILES: i32 = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AbbotOrder {
    /// Follow a General: the crew heals its army.
    AttachGeneral(EntityId),
    /// Stand in the town at a place and fetch relics for its Monastery.
    AttachTown(TileCoord),
    /// Fetch relics around where the Abbot stands now.
    CollectRelics,
    /// Give the Abbot back to its own judgement.
    Release,
}

impl GameWorld {
    pub fn issue_abbot_order(
        &mut self,
        player: PlayerId,
        abbot: EntityId,
        order: AbbotOrder,
    ) -> Result<(), EconomyError> {
        let Some(unit) = self
            .unit(abbot)
            .filter(|u| u.kind == UnitKind::Abbot && u.hp > 0)
        else {
            return Err(EconomyError::UnknownEntity);
        };
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !self.economy.abbots.records.contains_key(&abbot) {
            return Err(EconomyError::InvalidTarget);
        }
        let goal = match order {
            AbbotOrder::Release => None,
            AbbotOrder::CollectRelics => Some(AbbotGoal::Relics),
            AbbotOrder::AttachGeneral(general) => {
                if self.unit(general).is_none_or(|g| g.hp == 0) {
                    return Err(EconomyError::UnknownEntity);
                }
                self.attachable_general(player, general)
                    .ok_or(EconomyError::InvalidTarget)?;
                Some(AbbotGoal::General(general))
            }
            AbbotOrder::AttachTown(at) => {
                if !self.town_at(player, at) {
                    return Err(EconomyError::InvalidTarget);
                }
                Some(AbbotGoal::Town(at))
            }
        };
        if let Some(record) = self.economy.abbots.records.get_mut(&abbot) {
            record.goal = goal;
            record.held_by_king = goal.is_some();
        }
        // Take the turn now rather than at the next two-second beat.
        self.abbot_turn(abbot);
        Ok(())
    }

    /// An own, finished Town Center, Castle or Monastery lies near the place.
    fn town_at(&self, player: PlayerId, at: TileCoord) -> bool {
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        if !(0..width).contains(&at.x) || !(0..height).contains(&at.y) {
            return false;
        }
        [
            BuildingKind::TownCenter,
            BuildingKind::Castle,
            BuildingKind::Monastery,
        ]
        .into_iter()
        .any(|kind| {
            self.player_buildings_of(player, kind)
                .any(|b| b.hp > 0 && b.is_complete() && distance(b.footprint.min, at) <= TOWN_TILES)
        })
    }
}

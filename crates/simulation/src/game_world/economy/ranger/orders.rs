//! A player's orders to a Ranger. Each replaces its intent and is held by the King: nothing
//! else replaces it until the player releases it.
use super::RangerGoal;
use crate::{EconomyError, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RangerOrder {
    /// Walk the crew around the place to find what is there.
    Sweep(TileCoord),
    /// Stand the crew on posts around the place.
    Watch(TileCoord),
    /// Give the Ranger back to its own judgement.
    Release,
}

impl GameWorld {
    pub fn issue_ranger_order(
        &mut self,
        player: PlayerId,
        ranger: EntityId,
        order: RangerOrder,
    ) -> Result<(), EconomyError> {
        let Some(unit) = self
            .unit(ranger)
            .filter(|u| u.kind == UnitKind::Ranger && u.hp > 0)
        else {
            return Err(EconomyError::UnknownEntity);
        };
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !self.economy.rangers.records.contains_key(&ranger) {
            return Err(EconomyError::InvalidTarget);
        }
        let goal = match order {
            RangerOrder::Release => None,
            RangerOrder::Sweep(at) => Some(RangerGoal::Sweep(self.on_map(at)?)),
            RangerOrder::Watch(at) => Some(RangerGoal::Watch(self.on_map(at)?)),
        };
        if let Some(record) = self.economy.rangers.records.get_mut(&ranger) {
            record.goal = goal;
            record.held_by_king = goal.is_some();
        }
        // Take the turn now rather than at the next two-second beat.
        self.ranger_turn(ranger);
        Ok(())
    }

    fn on_map(&self, at: TileCoord) -> Result<TileCoord, EconomyError> {
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        if (0..width).contains(&at.x) && (0..height).contains(&at.y) {
            Ok(at)
        } else {
            Err(EconomyError::InvalidTarget)
        }
    }
}

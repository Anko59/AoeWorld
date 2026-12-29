//! A player's orders to a seated Governor. Each replaces its intent and is held by the King
//! (`Office::direct_intent`): no ruler or council seat may replace it until it is released or done.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GovernorOrder {
    /// Set the resource mix of the province's Stewards.
    Focus([u8; 4]),
    /// Found a Town Center near a place.
    FoundTown(TileCoord),
    /// Train a Steward at the Town Center at a place.
    TrainSteward(TileCoord),
    /// Give the office back to its own judgement.
    Release,
}

impl GameWorld {
    pub fn issue_governor_order(
        &mut self,
        player: PlayerId,
        governor: EntityId,
        order: GovernorOrder,
    ) -> Result<(), EconomyError> {
        let Some(office) = self.office_held_by(OfficeRank::Governor, governor) else {
            let on_map = self
                .unit(governor)
                .is_some_and(|u| u.kind == UnitKind::Governor && u.hp > 0);
            return Err(if on_map {
                EconomyError::InvalidTarget
            } else {
                EconomyError::UnknownEntity
            });
        };
        if office.player != player {
            return Err(EconomyError::NotOwner);
        }
        let (id, seat, province) = (office.id, office.territory.seat, office.territory.province);
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        let place = |at: TileCoord| {
            if (0..width).contains(&at.x) && (0..height).contains(&at.y) {
                Ok(at)
            } else {
                Err(EconomyError::InvalidTarget)
            }
        };
        let (goal, at) = match order {
            GovernorOrder::Release => {
                self.economy.offices.clear_intent(id);
                return Ok(());
            }
            GovernorOrder::Focus(weights) => {
                if !(StewardSettings {
                    weights,
                    ..StewardSettings::default()
                })
                .is_valid()
                {
                    return Err(EconomyError::InvalidStewardSettings);
                }
                (GovernorGoal::Focus(weights), seat)
            }
            GovernorOrder::FoundTown(at) => (
                GovernorGoal::FoundTown {
                    managed: self.economy.managed,
                },
                place(at)?,
            ),
            GovernorOrder::TrainSteward(at) => (GovernorGoal::TrainSteward, place(at)?),
        };
        let intent = Intent {
            goal: Goal::Governor(goal),
            at,
            priority: u8::MAX,
            deadline: None,
        };
        if !self.economy.offices.direct(player, id, intent) {
            return Err(EconomyError::InvalidTarget);
        }
        if let Some(work) = self.governor_ordered(id) {
            self.economy.offices.restart_wait(id, work);
        }
        // A new mix reaches the Stewards already seated at once.
        if let (GovernorGoal::Focus(weights), Some(province)) = (goal, province) {
            let stewards: Vec<_> = self
                .province_sites(player, province)
                .towns
                .iter()
                .filter_map(|town| town.steward)
                .collect();
            for steward in stewards {
                self.set_steward_weights(player, steward, weights);
            }
        }
        // Decide on the next tick rather than at the next five-second turn.
        self.economy.offices.wake_governor(id, self.tick.0 + 1);
        self.refresh_governor_status(governor);
        Ok(())
    }
}

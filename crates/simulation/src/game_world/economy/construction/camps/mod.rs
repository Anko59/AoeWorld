//! The war camps each player laid out, kept with the match and its saves. They
//! are drawings: placing one gives ordinary building orders.
use super::*;
use aoe_core::{Camp, CampPiece, CampShape, Camps};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) type SavedCamps = BTreeMap<PlayerId, Arc<Camps>>;

impl GameWorld {
    /// The player's camps. Whoever keeps the pointer sees a new one after a change.
    pub fn camps(&self, player: PlayerId) -> Option<Arc<Camps>> {
        self.economy.camps.get(&player).cloned()
    }

    /// Keeps a camp at `index`, one past the last for a new one; none removes it.
    pub fn set_camp(
        &mut self,
        player: PlayerId,
        index: usize,
        camp: Option<Camp>,
    ) -> Result<(), EconomyError> {
        if !self.economy.players.contains_key(&player) {
            return Err(EconomyError::NotOwner);
        }
        if camp
            .as_ref()
            .is_some_and(|camp| !camp.valid(|kind| self.camp_shape(player, kind)))
        {
            return Err(EconomyError::InvalidFootprint);
        }
        let camps = self.economy.camps.entry(player).or_default();
        if !Arc::make_mut(camps).set(index, camp) {
            return Err(EconomyError::InvalidTarget);
        }
        Ok(())
    }

    /// Every saved camp must still be one the player could have made.
    pub(crate) fn restore_camps(&mut self, camps: SavedCamps) -> bool {
        let valid = camps.iter().all(|(&player, camps)| {
            self.economy.players.contains_key(&player)
                && camps
                    .0
                    .iter()
                    .all(|camp| camp.valid(|kind| self.camp_shape(player, kind)))
        });
        self.economy.camps = camps;
        valid
    }

    fn camp_shape(&self, player: PlayerId, code: u8) -> Option<CampShape> {
        let kind = BuildingKind::from_code(code)?;
        let entry =
            crate::civilisation::Catalogue(self.civilisation_rules(player)).building(kind)?;
        if entry.shoreline || !entry.buildable {
            return None;
        }
        Some(CampShape {
            piece: kind.camp_piece()?,
            size: self.building_footprint(player, kind),
        })
    }
}

impl BuildingKind {
    /// What a building is in a war camp. Those that need water, are only
    /// reached by an upgrade have no place in one.
    pub const fn camp_piece(self) -> Option<CampPiece> {
        Some(match self {
            Self::Dock | Self::FishTrap | Self::Bridge | Self::GuardTower | Self::Keep => {
                return None;
            }
            Self::Road => CampPiece::Road,
            Self::PalisadeWall => CampPiece::Wall(0),
            Self::StoneWall => CampPiece::Wall(1),
            Self::PalisadeGate => CampPiece::Gate(0),
            Self::StoneGate => CampPiece::Gate(1),
            _ => CampPiece::Building,
        })
    }
}

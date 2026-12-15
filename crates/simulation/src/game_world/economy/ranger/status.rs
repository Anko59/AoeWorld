//! What the owner sees of a Ranger: the card on its unit record.
use super::RangerGoal;
use crate::GameWorld;
use aoe_core::{EntityId, TileCoord};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RangerStatus {
    /// Scouts of the crew, against the design capacity of eight.
    pub crew: u8,
    /// Enemy units the crew sees now.
    pub sighted: u8,
    /// Where the crew last saw an enemy.
    pub last_sighting: Option<TileCoord>,
    pub held_by_king: bool,
    pub goal: Option<RangerGoal>,
}

impl GameWorld {
    /// The cards of a player's living Rangers, in id order.
    pub fn ranger_cards(&self, player: aoe_core::PlayerId) -> Vec<(EntityId, RangerStatus)> {
        self.economy
            .rangers
            .by_player
            .get(&player)
            .into_iter()
            .flatten()
            .filter_map(|&id| Some((id, self.ranger_status(id)?)))
            .collect()
    }

    pub fn ranger_status(&self, id: EntityId) -> Option<RangerStatus> {
        let ranger = self.economy.rangers.records.get(&id)?;
        Some(RangerStatus {
            crew: u8::try_from(ranger.crew.len()).unwrap_or(u8::MAX),
            sighted: ranger.sighted,
            last_sighting: ranger.last_sighting,
            held_by_king: ranger.held_by_king,
            goal: ranger.goal,
        })
    }
}

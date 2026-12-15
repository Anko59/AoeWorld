//! What the owner sees of an Abbot: the card on its unit record.
use super::AbbotGoal;
use crate::GameWorld;
use aoe_core::EntityId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AbbotStatus {
    /// Monks of the crew, against the design capacity of ten.
    pub crew: u8,
    /// Crew monks carrying a relic.
    pub carrying: u8,
    pub held_by_king: bool,
    pub goal: Option<AbbotGoal>,
}

impl GameWorld {
    /// The cards of a player's living Abbots, in id order.
    pub fn abbot_cards(&self, player: aoe_core::PlayerId) -> Vec<(EntityId, AbbotStatus)> {
        self.economy
            .abbots
            .by_player
            .get(&player)
            .into_iter()
            .flatten()
            .filter_map(|&id| Some((id, self.abbot_status(id)?)))
            .collect()
    }

    pub fn abbot_status(&self, id: EntityId) -> Option<AbbotStatus> {
        let abbot = self.economy.abbots.records.get(&id)?;
        Some(AbbotStatus {
            crew: u8::try_from(abbot.crew.len()).unwrap_or(u8::MAX),
            carrying: abbot.carrying,
            held_by_king: abbot.held_by_king,
            goal: abbot.goal,
        })
    }
}

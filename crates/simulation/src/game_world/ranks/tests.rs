use super::*;
use crate::GameWorldError;

impl GameWorld {
    /// Set up a saved file without first marching a campaign-sized army.
    pub(in crate::game_world) fn enlist(
        &mut self,
        head: EntityId,
        count: u16,
    ) -> Result<(), GameWorldError> {
        if count == 0 {
            return Ok(());
        }
        let unit = self.unit(head).ok_or(GameWorldError::UnknownEntity)?;
        let file = (1..=count)
            .map(|n| Ok(Soldier::new(self.allocate_entity_id()?, i32::from(n))))
            .collect::<Result<Vec<_>, GameWorldError>>()?;
        self.ranks.put(head, file);
        self.change_unit_census(unit.player, None, Some(unit.kind), u32::from(count));
        if let Some(player) = self.economy.players.get_mut(&unit.player) {
            player.population_used += u32::from(count);
        }
        self.wake_player_training(unit.player);
        Ok(())
    }
}

use super::WorldSnapshot;
use aoe_core::PlayerId;
use std::collections::BTreeSet;

impl WorldSnapshot {
    pub(super) fn civilisation_balances_are_valid(&self, players: &BTreeSet<PlayerId>) -> bool {
        self.harvest_progress_is_valid(players)
            && self
                .combat_reward_remainders
                .iter()
                .all(|(player, remainders)| {
                    players.contains(player)
                        && remainders != &[0; 4]
                        && remainders.iter().all(|&rest| rest < 10_000)
                })
    }
}

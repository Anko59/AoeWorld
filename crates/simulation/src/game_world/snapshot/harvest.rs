use super::WorldSnapshot;
use aoe_core::PlayerId;
use std::collections::BTreeSet;

impl WorldSnapshot {
    pub(super) fn harvest_progress_is_valid(&self, players: &BTreeSet<PlayerId>) -> bool {
        let native_seats: BTreeSet<_> = self
            .civilisations
            .iter()
            .map(|(player, _)| *player)
            .collect();
        self.harvest_progress
            .iter()
            .all(|(&(player, source), &progress)| {
                usize::from(source) < crate::civilisation::GATHER_SOURCES
                    && (players.contains(&player) || native_seats.contains(&player))
                    && progress.valid()
            })
    }
}

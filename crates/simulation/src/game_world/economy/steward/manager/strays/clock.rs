//! How long a villager has stood idle, and how often no town was found for it.
use super::super::transfer::TownSearch;
use crate::GameWorld;
use aoe_core::{EntityId, PlayerId, WorldPosition};

/// An idle villager's clock. `misses` only feeds a count, so it is neither saved nor hashed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IdleClock {
    pub(crate) since: u64,
    /// Where it stood when the clock started.
    pub(crate) at: WorldPosition,
    /// Searches on this clock that found no town.
    misses: u32,
}

impl IdleClock {
    pub(crate) fn new(since: u64, at: WorldPosition) -> Self {
        Self {
            since,
            at,
            misses: 0,
        }
    }
}

impl GameWorld {
    /// Counts a search that found no town and why.
    pub(super) fn stray_missed(&mut self, player: PlayerId, worker: EntityId, search: &TownSearch) {
        let counts = &mut self.route_metrics;
        counts.stray_misses += 1;
        if search.pending {
            counts.stray_unknown += 1;
            return;
        }
        if search.room {
            counts.stray_no_way += 1;
        } else {
            counts.stray_no_room += 1;
        }
        if let Some(clock) = self.economy.steward_idle_since.get_mut(&(player, worker)) {
            counts.stray_repeats += u64::from(clock.misses > 0);
            clock.misses += 1;
        }
    }

    /// The idle clocks as saved records.
    pub(crate) fn idle_clock_records(&self) -> Vec<(PlayerId, EntityId, u64, WorldPosition)> {
        self.economy
            .steward_idle_since
            .iter()
            .map(|(&(player, id), clock)| (player, id, clock.since, clock.at))
            .collect()
    }

    /// Restores the idle clocks from saved records.
    pub(crate) fn restore_idle_clocks(
        &mut self,
        records: &[(PlayerId, EntityId, u64, WorldPosition)],
    ) {
        self.economy.steward_idle_since = records
            .iter()
            .map(|&(player, id, since, at)| ((player, id), IdleClock::new(since, at)))
            .collect();
    }
}

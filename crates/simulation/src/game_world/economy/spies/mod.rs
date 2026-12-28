//! The Spy (#2133, Story #2096): scouting without shared vision. A Spy is a disguised unit,
//! trained at the Castle. Enemy military never auto-targets it and a player may not order an
//! attack on it until it is revealed. It is revealed for ten seconds, and for as long as the
//! condition holds, when it attacks, stands in an enemy Town Center's or tower's sight, or is
//! in sight of an enemy scout (the Scout line). Only spies are evaluated, each twice a second.
use crate::GameWorld;
use crate::game_world::IdMap;
use aoe_core::{EntityId, PlayerId};

mod exposure;
mod hash;
mod kings;
pub(crate) use kings::Intelligence;
#[cfg(test)]
mod tests;

/// How long a reveal lasts after its last cause, in seconds.
pub const REVEAL_SECONDS: u64 = 10;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spy {
    pub(crate) player: PlayerId,
    /// The disguise holds from this tick on; before it the Spy is a plain enemy unit.
    pub(crate) revealed_until: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Manager {
    pub(crate) records: IdMap<Spy>,
    /// Times a hidden spy became revealed, cumulative (benchmark row); not saved.
    pub(crate) revealed: u64,
    pub(crate) intel: Intelligence,
}

impl GameWorld {
    pub(crate) fn register_spy(&mut self, id: EntityId, player: PlayerId) {
        self.economy.spies.records.insert(
            id,
            Spy {
                player,
                revealed_until: 0,
            },
        );
    }

    pub(crate) fn forget_spy(&mut self, id: EntityId) {
        if self.economy.spies.records.remove(&id).is_some() {
            self.ranger_lost_spy(id);
        }
    }

    /// Whether `id` is a Spy whose disguise holds now.
    pub(crate) fn spy_hidden(&self, id: EntityId) -> bool {
        self.economy
            .spies
            .records
            .get(&id)
            .is_some_and(|spy| spy.revealed_until <= self.tick.0)
    }

    /// Whether `id` is a Spy that enemies can see for what it is.
    pub fn spy_revealed(&self, id: EntityId) -> bool {
        self.economy
            .spies
            .records
            .get(&id)
            .is_some_and(|spy| spy.revealed_until > self.tick.0)
    }

    /// Ticks left of a Spy's reveal (zero when hidden); what a save keeps.
    pub(crate) fn spy_reveal_left(&self, id: EntityId) -> Option<u64> {
        let spy = self.economy.spies.records.get(&id)?;
        Some(spy.revealed_until.saturating_sub(self.tick.0))
    }

    pub(crate) fn restore_spy_reveal(&mut self, id: EntityId, left: u64) {
        let until = self.tick.0 + left;
        if let Some(spy) = self.economy.spies.records.get_mut(&id) {
            spy.revealed_until = until;
        }
    }

    /// Reveals (or keeps revealed) a Spy for the next ten seconds.
    pub(crate) fn reveal_spy(&mut self, id: EntityId) {
        let now = self.tick.0;
        let until = now + REVEAL_SECONDS * u64::from(self.config.tick_hz);
        let Some(spy) = self.economy.spies.records.get_mut(&id) else {
            return;
        };
        let fresh = spy.revealed_until <= now;
        spy.revealed_until = spy.revealed_until.max(until);
        if fresh {
            self.economy.spies.revealed += 1;
            if !self.fog_disabled()
                && let Some(unit) = self.unit(id)
            {
                let chunk = aoe_core::ChunkCoord::from_position(unit.position);
                self.meet_in_chunks(&mut [(chunk.x, chunk.y)]);
            }
        }
    }

    /// Times a hidden spy became revealed, cumulative.
    pub fn spies_revealed(&self) -> u64 {
        self.economy.spies.revealed
    }
}

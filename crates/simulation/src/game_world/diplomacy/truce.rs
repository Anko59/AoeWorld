//! A truce: for its length neither realm's units attack the other, and it
//! cannot be broken. And what happened between realms, for whoever watches.
use std::collections::{BTreeMap, BTreeSet};

use aoe_core::{EntityId, PlayerId, REFERENCE_HZ};
use serde::{Deserialize, Serialize};

use super::seat_pair;
use crate::game_world::{EconomyError, GameWorld};

/// One thing between two realms, once for the pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiplomacyEvent {
    /// At `REFERENCE_HZ`, whatever rate the world steps at.
    pub tick: u64,
    /// Who made it happen: for land, the giver.
    pub from: PlayerId,
    /// The other side: for land, the receiver.
    pub to: PlayerId,
    pub kind: DiplomacyEventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiplomacyEventKind {
    /// `until` is at `REFERENCE_HZ` too.
    Truce {
        until: u64,
    },
    Alliance,
    War,
    /// An exchange was signed. Only the participants see its terms.
    Deal {
        offer: u32,
    },
    /// A domain changed hands; its seat stood at this tile.
    Land {
        x: i32,
        y: i32,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Peace {
    /// The tick each pair's truce ends at.
    pub(super) truces: BTreeMap<(PlayerId, PlayerId), u64>,
    pub(super) deals: super::deals::Deals,
    events: Vec<DiplomacyEvent>,
}

impl Peace {
    pub(crate) fn any(&self) -> bool {
        !self.truces.is_empty()
    }

    pub(crate) fn until(&self, a: PlayerId, b: PlayerId, now: u64) -> Option<u64> {
        let end = self.truces.get(&seat_pair(a, b)).copied();
        end.filter(|&end| end > now)
    }

    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        self.deals.retime(&at);
        for end in self.truces.values_mut() {
            *end = at(*end);
        }
    }

    pub(crate) fn valid(&self, players: &BTreeSet<PlayerId>, now: u64) -> bool {
        let known =
            |a: PlayerId, b: PlayerId| a != b && players.contains(&a) && players.contains(&b);
        self.deals.valid(players, now)
            && self.truces.keys().all(|&(a, b)| a < b && known(a, b))
            && self.events.iter().all(|e| known(e.from, e.to))
    }

    pub(crate) fn hash(&self, hash: &mut blake3::Hasher) {
        self.deals.hash(hash);
        if !self.truces.is_empty() {
            hash.update(b"truces\0");
            hash.update(&(self.truces.len() as u64).to_le_bytes());
            for ((a, b), end) in &self.truces {
                hash.update(&a.0.to_le_bytes());
                hash.update(&b.0.to_le_bytes());
                hash.update(&end.to_le_bytes());
            }
        }
    }
}

impl GameWorld {
    /// Starts a truce of `ticks`, or lengthens the one that runs.
    pub fn agree_truce(
        &mut self,
        a: PlayerId,
        b: PlayerId,
        ticks: u64,
    ) -> Result<(), EconomyError> {
        self.validate_diplomacy_pair(a, b)?;
        self.start_truce(a, b, ticks);
        Ok(())
    }

    pub(super) fn start_truce(&mut self, a: PlayerId, b: PlayerId, ticks: u64) {
        let end = self.tick.0.saturating_add(ticks);
        if ticks == 0 || self.truce_until(a, b).is_some_and(|old| old >= end) {
            return;
        }
        let pair = seat_pair(a, b);
        if let Some(old) = self.diplomacy.peace.truces.insert(pair, end) {
            self.diplomacy.truce_dates.cancel(pair, old);
        } else {
            self.diplomacy.truces_started += 1;
            self.cease_fire(a, b);
        }
        self.diplomacy.truce_dates.start(pair, end);
        self.diplomacy.last_hostile_ticks.remove(&pair);
        for (seat, other) in [(a, b), (b, a)] {
            if let Some(opponents) = self.diplomacy.opponents.get_mut(&seat) {
                opponents.remove(&other);
            }
        }
        let until = self.reference_tick(end);
        self.record_diplomacy_event(a, b, DiplomacyEventKind::Truce { until });
    }

    /// Direct orders can target a neutral. Drop them now, even when the truce
    /// ends before the next reload, held round or projectile impact. Only
    /// weapons in use need a look, once when the pair signs.
    fn cease_fire(&mut self, a: PlayerId, b: PlayerId) {
        let between = |player, target| {
            let other = if player == a {
                b
            } else if player == b {
                a
            } else {
                return false;
            };
            self.combat_owner(target) == Some(other)
        };
        let fighters: Vec<_> = self
            .combat
            .attackers
            .iter()
            .filter_map(|(&id, attack)| {
                between(self.combat_owner(id)?, attack.target).then_some(id)
            })
            .collect();
        let towers: Vec<_> = self
            .combat
            .tower_targets
            .iter()
            .filter_map(|(&id, &target)| between(self.combat_owner(id)?, target).then_some(id))
            .collect();
        let shots: Vec<_> = self
            .projectiles()
            .filter(|p| between(p.player, p.target))
            .map(|p| p.id)
            .collect();
        let mut changed = Vec::new();
        self.leave_groups(&fighters);
        for id in fighters {
            self.release_held_attacker(id, &mut changed);
            self.demand_cancelled(id);
            self.end_attack(id, &mut changed);
            self.set_movement_error(self.lookup[&id], None);
        }
        for id in towers {
            self.combat.tower_targets.remove(&id);
        }
        for id in shots {
            if let Some(p) = self.combat.projectiles.remove(&id) {
                self.combat.impacts.remove(&(p.impact, id));
                self.combat
                    .records
                    .finish_attack((p.attacker, p.player), self.statistics_tick());
            }
        }
    }

    pub(in crate::game_world) fn combat_owner(&self, id: EntityId) -> Option<PlayerId> {
        self.lookup
            .get(&id)
            .map(|&i| self.units[i].state.player)
            .or_else(|| self.economy.buildings.get(&id).map(|b| b.player))
    }

    /// The tick the truce between `a` and `b` ends at, while one runs.
    pub fn truce_until(&self, a: PlayerId, b: PlayerId) -> Option<u64> {
        self.diplomacy.peace.until(a, b, self.tick.0)
    }

    /// Whether `a`'s weapons leave `b` alone: allies, or in a truce.
    #[inline]
    pub(crate) fn spared(&self, a: PlayerId, b: PlayerId) -> bool {
        self.allied_seats(a, b) || (self.diplomacy.peace.any() && self.truce_until(a, b).is_some())
    }

    /// Everything that happened between realms, oldest first.
    pub fn diplomacy_events(&self) -> &[DiplomacyEvent] {
        &self.diplomacy.peace.events
    }

    pub(crate) fn record_diplomacy_event(
        &mut self,
        from: PlayerId,
        to: PlayerId,
        kind: DiplomacyEventKind,
    ) {
        let tick = self.reference_tick(self.tick.0);
        let event = DiplomacyEvent {
            tick,
            from,
            to,
            kind,
        };
        self.diplomacy.peace.events.push(event);
    }

    fn reference_tick(&self, tick: u64) -> u64 {
        let hz = u64::from(self.config.tick_hz.max(1));
        tick.saturating_mul(u64::from(REFERENCE_HZ)) / hz
    }

    /// Ends the truces whose time is up: those who waited look again.
    pub(crate) fn advance_truces(&mut self) {
        while let Some(pair) = self.diplomacy.truce_dates.pop_due(self.tick.0) {
            self.diplomacy.peace.truces.remove(&pair);
            for player in [pair.0, pair.1] {
                self.combat.quiet.rouse_player(player);
                self.wake_parked_formations(Some(player));
            }
        }
    }
}

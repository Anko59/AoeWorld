//! Restore the outstanding weapon time of fighters still in contact.
use super::{EntityId, GameWorld, ROUND_TICKS};
use crate::game_world::snapshot::{Engagement, SavedWork, UnitRecord};

impl GameWorld {
    /// Only a live attack on a member of this very battle has weapon time to keep.
    pub(crate) fn saved_engagement(&self, id: EntityId) -> SavedWork {
        let held = &self.combat.held;
        if let Some(key) = held.members.get(&id)
            && let Some(a) = self.combat.attackers.get(&id)
            && held.members.get(&a.target) == Some(key)
            && self.spot(a.target).is_some()
            && let Some(entry) = held.battles.get(key)
            && let Some(member) = entry.members.get(&id)
            && member.from != u64::MAX
        {
            let period = self.config.ticks(ROUND_TICKS);
            let delay = period - (self.tick.0 % period + period - entry.phase) % period;
            return SavedWork::Engaged(Box::new(Engagement {
                from: member.from,
                charge: member.charge,
                round: self.tick.0.saturating_add(delay),
            }));
        }
        SavedWork::Idle
    }

    /// Orders and weapon stats have already been restored. Apply clocks only
    /// after a legal clash of the same opponents on the current terrain.
    pub(crate) fn resume_engagements(&mut self, units: &[UnitRecord]) {
        let now = self.tick.0;
        let interval = self.config.ticks(ROUND_TICKS);
        // First re-form the battles from legal contact. A target that is
        // still marching can be stopped by a later pair in the same pass.
        let mut clocks = Vec::new();
        let mut deferred = Vec::new();
        for record in units {
            let SavedWork::Engaged(clock) = &record.gather else {
                continue;
            };
            let id = record.unit.id;
            let Some(target) = self
                .combat
                .attackers
                .get(&id)
                .map(|a| a.target)
                .filter(|&target| Some(target) == record.unit.attack_target)
            else {
                continue;
            };
            clocks.push((record, target, clock));
            if self.in_contact(id, target) {
                self.hold_clash(&[id], &[target]);
            } else {
                deferred.push((id, target));
            }
        }
        for (id, target) in deferred {
            if self.in_contact(id, target) {
                self.hold_clash(&[id], &[target]);
            }
        }

        // The map position stays put while a fighter pays for an
        // approach. Restoring that time requires the same target in the
        // same battle and a route that is still clear.
        for (record, target, clock) in clocks {
            let id = record.unit.id;
            let held = &self.combat.held;
            let Some(&key) = held.members.get(&id) else {
                continue;
            };
            if held.members.get(&target) != Some(&key) || !self.in_contact(id, target) {
                continue;
            }
            let stats = self.unit_state_stats(&record.unit);
            let period = u64::from(self.attack_period_ticks(stats.attack_period_centiseconds));
            if let Some(entry) = self.combat.held.battles.get_mut(&key)
                && let Some(member) = entry.members.get_mut(&id)
            {
                member.from = clock
                    .from
                    .clamp(now.saturating_sub(interval), member.from.max(now));
                member.charge = clock.charge.min(period);
                entry.phase = clock.round % interval;
            }
        }
    }
}

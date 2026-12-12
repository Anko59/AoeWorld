//! AI outposts report contacts by sector. A volunteer looks once for
//! nearby idle soldiers of the same player. The rest can rally to its
//! contact, provided they are still free and the enemy is in local sight.
use super::*;
use std::collections::BTreeMap;

impl GameWorld {
    /// Formation alarms serve a sleeping escort. The remaining soldiers
    /// take their ordinary turns, including rechecks after detachment.
    pub(super) fn patrol_rotation(&mut self, tick: u64, period: u64) -> Vec<EntityId> {
        let (mut ids, escorts) =
            if self.formations.column_turn == 0 || self.vision.human_seats.is_empty() {
                (self.combat.quiet.awake.turn(tick, period), 0)
            } else {
                self.combat
                    .quiet
                    .awake
                    .unescorted_turn(tick, period, &self.formations.escorted)
            };
        self.route_metrics.escort_turns += escorts;
        if !self.vision.human_seats.is_empty() {
            let before = ids.len();
            ids.retain(|&id| {
                if self.has_collective_look(id) {
                    self.combat.quiet.awake.delegated.insert(id);
                    return false;
                }
                self.combat.quiet.leave_patrol(id);
                true
            });
            self.route_metrics.collective_turns += (before - ids.len()) as u64;
        }
        ids
    }

    pub(super) fn post_sentries(
        &mut self,
        ids: &mut Vec<EntityId>,
        second: u64,
    ) -> Vec<(EntityId, EntityId)> {
        if self.vision.human_seats.is_empty() {
            return Vec::new();
        }
        let mut sentries = BTreeMap::new();
        let mut reserves = Vec::new();
        let before = ids.len();
        let tick = self.tick.0;
        ids.retain(|&id| {
            let Some(&index) = self.lookup.get(&id) else {
                return false;
            };
            let stored = &self.units[index];
            let u = &stored.state;
            if stored.formation.is_some()
                || u.hp == 0
                || u.auto_scout
                || u.holds_relic
                || u.kind == UnitKind::Villager
                || u.kind.is_naval()
                || u.stance != CombatStance::Aggressive
                || !super::super::office::plain_weapon(u.kind)
                || self.vision.human_seats.contains(&u.player)
                || self.watched_tile(u.position.tile_floor())
            {
                return true;
            }

            // Soldiers already in pursuit still fight on the ordinary
            // attacker clock. They consider a different diversion only on
            // the strategic turn, like a lone marcher. A hit can wake them.
            let now = tick + u64::from(id.0);
            if !now.is_multiple_of(second) {
                self.combat.quiet.awake.idle(id);
                return false;
            }
            if !self.stands_idle(u) || self.embarked(id) {
                return true;
            }
            let tile = u.position.tile_floor();
            let cell = (u.player, tile.x.div_euclid(6), tile.y.div_euclid(6));
            let lookout = sentries.entry(cell).or_insert(id);
            if *lookout != id {
                self.combat.quiet.awake.idle(id);
                reserves.push((id, *lookout));
                return false;
            }
            true
        });
        self.route_metrics.outpost_turns += (before - ids.len()) as u64;
        self.route_metrics.outpost_relays += reserves.len() as u64;
        reserves
    }

    pub(super) fn rally_sentries(
        &mut self,
        reserves: Vec<(EntityId, EntityId)>,
        changed: &mut Vec<EntityId>,
    ) {
        for (id, lookout) in reserves {
            let Some(target) = self.combat.attackers.get(&lookout).map(|a| a.target) else {
                continue;
            };
            let Some(u) = self.unit(id) else { continue };
            if !self.stands_idle(&u) || u.hp == 0 || self.embarked(id) {
                continue;
            }
            let Some((_, _, los)) = self.unit_observer(&u) else {
                continue;
            };
            let reach = i64::from(los) * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
            if self
                .attack_order_goal(target, u.player, true)
                .is_some_and(|g| g.distance_squared(u.position) <= reach * reach)
            {
                self.begin_autonomous_attack(id, target, u.position);
                self.route_metrics.outpost_rallies += 1;
                changed.push(id);
            }
        }
    }
}

#[cfg(test)]
mod tests;

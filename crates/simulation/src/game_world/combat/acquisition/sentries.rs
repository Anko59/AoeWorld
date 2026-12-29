//! AI outposts report contacts by sector. A volunteer looks once for
//! nearby idle soldiers of the same player. The rest can rally to its
//! contact, provided they are still free and the enemy is in local sight.
use super::*;

impl GameWorld {
    /// Formation alarms serve a sleeping escort. The remaining soldiers
    /// take their ordinary turns, including rechecks after detachment.
    pub(super) fn patrol_rotation(&mut self, tick: u64, period: u64) -> Vec<EntityId> {
        let (ids, escorts) = if self.vision.human_seats.is_empty() {
            (self.combat.quiet.awake.turn(tick, period), 0)
        } else {
            self.combat
                .quiet
                .awake
                .unescorted_turn(tick, period, &self.formations.escorted)
        };
        self.route_metrics.escort_turns += escorts;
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
        // Reports are shared only within this pass. A dead, busy or
        // departing volunteer cannot keep the post on the next turn,
        // and there is no hidden state to reconstruct on load.
        let mut sentries = std::collections::BTreeMap::new();
        let mut reserves = Vec::new();
        let before = ids.len();
        let tick = self.tick.0;
        // What each soldier's turn is, read side by side; the shared lookouts
        // are then agreed in id order.
        enum Turn {
            Delegated,
            Gone,
            Look,
            Rest,
            Watch((aoe_core::PlayerId, i32, i32)),
        }
        let turns = crate::game_world::parallel::scan(ids, |&id| {
            // Delegation and the sentry test read the same formation and
            // position. Decide both while the unit is on this worker.
            if self.has_collective_look(id) {
                return Turn::Delegated;
            }
            let Some(&index) = self.lookup.get(&id) else {
                return Turn::Gone;
            };
            let stored = &self.units[index];
            let u = &stored.state;
            if stored.formation.is_some()
                || u.hp == 0
                || u.auto_scout
                || u.holds_relic
                || u.stance != CombatStance::Aggressive
                || !super::super::office::plain_weapon(u.kind)
                || u.kind == UnitKind::Villager
                || u.kind.is_naval()
                || self.vision.human_seats.contains(&u.player)
                || self.watched_tile(u.position.tile_floor())
            {
                return Turn::Look;
            }
            // As for a lone marcher, only reconsider a diversion once
            // a second. Neither the attack clock nor a direct hit waits.
            if !(tick + u64::from(id.0)).is_multiple_of(second) {
                return Turn::Rest;
            }
            if !self.stands_idle(u) || self.embarked(id) {
                return Turn::Look;
            }
            let tile = u.position.tile_floor();
            Turn::Watch((u.player, tile.x.div_euclid(6), tile.y.div_euclid(6)))
        });
        let mut turns = turns.into_iter();
        let mut delegated = 0;
        ids.retain(|&id| {
            let turn = turns.next();
            if matches!(turn, Some(Turn::Delegated)) {
                self.combat.quiet.awake.delegated.insert(id);
                delegated += 1;
                return false;
            }
            self.combat.quiet.leave_patrol(id);
            let cell = match turn {
                Some(Turn::Watch(cell)) => cell,
                Some(Turn::Look) => return true,
                Some(Turn::Rest) => {
                    self.combat.quiet.awake.idle(id);
                    return false;
                }
                Some(Turn::Gone | Turn::Delegated) | None => return false,
            };
            let lookout = *sentries.entry(cell).or_insert(id);
            // Everyone sees their own sector at least once every four
            // idle turns, even behind a lower id with the same phase.
            // Dividing the id by the phase count spreads a single cohort.
            let own_turn = (tick / second) % 4 == (u64::from(id.0) / second) % 4;
            if lookout == id || own_turn {
                return true;
            }
            self.combat.quiet.awake.idle(id);
            reserves.push((id, lookout));
            false
        });
        self.route_metrics.collective_turns += delegated as u64;
        self.route_metrics.outpost_turns += (before - ids.len() - delegated) as u64;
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

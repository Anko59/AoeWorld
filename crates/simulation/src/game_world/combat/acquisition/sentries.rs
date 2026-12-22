//! AI outposts report contacts by sector. A volunteer looks once for
//! nearby idle soldiers of the same player. The rest can rally to its
//! contact, provided they are still free and the enemy is in local sight.
use super::*;

fn tick_prunes(tick: u64, period: u64) -> bool {
    tick.is_multiple_of(period.max(1))
}

impl GameWorld {
    /// Formation alarms serve a sleeping escort. The remaining soldiers
    /// take their ordinary turns, including rechecks after detachment.
    pub(super) fn patrol_rotation(&mut self, tick: u64, period: u64) -> Vec<EntityId> {
        let (mut ids, escorts) = if self.vision.human_seats.is_empty() {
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
            let looks =
                crate::game_world::parallel::par_map_each(&ids, |&id| self.has_collective_look(id));
            let mut looks = looks.into_iter();
            ids.retain(|&id| {
                if looks.next().unwrap_or(false) {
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
        if tick_prunes(self.tick.0, 8 * second) {
            let old = self.tick.0.saturating_sub(8 * second);
            self.combat.quiet.lookouts.retain(|_, (at, _)| *at > old);
        }
        let mut reserves = Vec::new();
        let hold = 4 * second;
        let before = ids.len();
        let tick = self.tick.0;
        // What each soldier's turn is, read side by side; the shared lookouts
        // are then agreed in id order.
        enum Turn {
            Gone,
            Look,
            Rest,
            Watch((aoe_core::PlayerId, i32, i32)),
        }
        let turns = crate::game_world::parallel::par_map_each(ids, |&id| {
            let Some(&index) = self.lookup.get(&id) else {
                return Turn::Gone;
            };
            let stored = &self.units[index];
            let u = &stored.state;
            if u.hp == 0
                || u.kind == UnitKind::Villager
                || u.kind.is_naval()
                || self.vision.human_seats.contains(&u.player)
                || self.watched_tile(u.position.tile_floor())
            {
                return Turn::Look;
            }
            // Where nobody watches, a marching army looks for itself at each
            // of its turns and a clash holds both sides: a soldier's own look
            // is a second a turn on the move or in a fight, and one in four
            // while it stands. A hit or an ally's call wakes it at once.
            let idle = self.stands_idle(u);
            let now = tick + u64::from(id.0);
            if !now.is_multiple_of(second) {
                return Turn::Rest;
            }
            if u.auto_scout
                || u.holds_relic
                || u.stance != CombatStance::Aggressive
                || !super::super::office::plain_weapon(u.kind)
                || !idle
                || self.embarked(id)
            {
                return Turn::Look;
            }
            let tile = u.position.tile_floor();
            Turn::Watch((u.player, tile.x.div_euclid(6), tile.y.div_euclid(6)))
        });
        let mut turns = turns.into_iter();
        ids.retain(|&id| {
            let cell = match turns.next() {
                Some(Turn::Watch(cell)) => cell,
                Some(Turn::Look) => return true,
                Some(Turn::Rest) => {
                    self.combat.quiet.awake.idle(id);
                    return false;
                }
                Some(Turn::Gone) | None => return false,
            };
            // One look a cell every few seconds, whoever's turn it is.
            let (at, lookout) = self.combat.quiet.lookouts.entry(cell).or_insert((tick, id));
            // A casualty or a change of allegiance leaves the post vacant.
            if *lookout != id
                && tick.saturating_sub(*at) < hold
                && self.lookup.get(lookout).is_some_and(|&index| {
                    let unit = &self.units[index].state;
                    unit.hp > 0 && unit.player == cell.0
                })
            {
                self.combat.quiet.awake.idle(id);
                reserves.push((id, *lookout));
                return false;
            }
            if *lookout == id && *at < tick && tick - *at < hold {
                self.combat.quiet.awake.idle(id);
                return false;
            }
            (*at, *lookout) = (tick, id);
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

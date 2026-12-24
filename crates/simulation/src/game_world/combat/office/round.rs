//! One round of a held battle: members that left go back to detail, each
//! fighter turns its banked weapon time into blows on its target, and a
//! battle with nobody left to strike ends.
use super::{Member, ROUND_TICKS};
use crate::GameWorld;
use crate::game_world::combat::tick::Goal;
use aoe_core::EntityId;

impl GameWorld {
    pub(super) fn resolve_due_rounds(&mut self, changed: &mut Vec<EntityId>) {
        let period = self.config.ticks(ROUND_TICKS);
        let now = self.tick.0;
        let due: Vec<u64> = self
            .combat
            .held
            .battles
            .iter()
            .filter_map(|(&battle, entry)| (now % period == entry.phase).then_some(battle))
            .collect();
        for battle in due {
            self.resolve_round(battle, changed);
        }
    }

    fn resolve_round(&mut self, battle: u64, changed: &mut Vec<EntityId>) {
        let now = self.tick.0;
        let Some(entry) = self.combat.held.battles.get(&battle) else {
            return;
        };
        let members: Vec<(EntityId, Member)> =
            entry.members.iter().map(|(&id, &m)| (id, m)).collect();
        // Members that died, were carried off or took a new order leave.
        let mut kept = Vec::with_capacity(members.len());
        for (id, member) in members {
            match self.stays_held(id, battle) {
                Some(true) => kept.push((id, member)),
                Some(false) => {
                    self.forget_member(battle, id);
                    self.release_member(id, member, now, changed);
                }
                None => self.forget_member(battle, id),
            }
        }
        self.combat.stats.round_members += kept.len() as u32;
        // Weapon time of every fighter alive at the start of the round: a
        // fighter killed during it still lands the blows it had banked.
        let mut strikes = Vec::with_capacity(kept.len());
        // Whom each strikes is read on the workers: in a battle of thousands
        // many look for their next enemy in the same round.
        let world = &*self;
        let own = crate::game_world::parallel::par_map_each(&kept, |&(id, _)| {
            world.own_held_target(id, battle)
        });
        let mut field = own.contains(&Own::Lost).then(|| world.battle_field(battle));
        let turns: Vec<_> = own.into_iter().zip(&kept).collect();
        let mut picks =
            crate::game_world::parallel::par_map_each(&turns, |&(own, &(id, _))| {
                match (own, &field) {
                    (Own::Target(target), _) => Some((target, None)),
                    (Own::Lost, Some(field)) => {
                        let (target, goal) = world.next_held_target(id, field)?;
                        Some((target, Some(goal)))
                    }
                    _ => None,
                }
            });
        // A ram can leave after the last building falls. Soldiers may have
        // picked it on the workers, or still have it as their own target.
        // Settle departures before banking any blows, in either ID order.
        let mut leaving: Vec<_> = kept
            .iter()
            .zip(&picks)
            .filter_map(|(&pair, pick)| {
                (pick.is_none() && self.combat.attackers.contains_key(&pair.0)).then_some(pair)
            })
            .collect();
        while !leaving.is_empty() {
            for (id, member) in leaving.drain(..) {
                self.forget_member(battle, id);
                self.release_member(id, member, now, changed);
            }
            // Only retry invalidated choices. Each further pass has at
            // least one fewer member, and the index checks membership.
            for (&(id, member), pick) in kept.iter().zip(&mut picks) {
                if pick.is_some_and(|(target, _)| {
                    self.combat.held.members.get(&target) != Some(&battle)
                }) {
                    let field = field.get_or_insert_with(|| self.battle_field(battle));
                    *pick = self
                        .next_held_target(id, field)
                        .map(|(target, goal)| (target, Some(goal)));
                    if pick.is_none() {
                        leaving.push((id, member));
                    }
                }
            }
        }
        for ((id, mut member), pick) in kept.into_iter().zip(picks) {
            let Some((target, goal)) = pick else {
                continue;
            };
            if let Some(goal) = goal {
                self.replace_target(battle, id, target, goal, &mut member);
            }
            if now < member.from {
                // Still walking into reach: its banked time waits.
                strikes.push((id, target, 0, 0, member));
                continue;
            }
            member.charge += now - member.from;
            member.from = now;
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let stats = self.unit_state_stats(&self.units[index].state);
            let period = u64::from(self.attack_period_ticks(stats.attack_period_centiseconds));
            let blows = member.charge / period;
            member.charge %= period;
            if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
                entry.members.insert(id, member);
            }
            // Record the strength of the file when its turn starts. A
            // casualty later in this round already earned the same blows.
            let strength = 1 + u64::from(self.ranks.count(id));
            strikes.push((id, target, blows, strength, member));
        }
        if strikes.is_empty() {
            self.dissolve_battle(battle, changed);
            return;
        }
        for (id, mut target, mut blows, strength, mut member) in strikes {
            while blows > 0 {
                if self.spot(target).is_none() {
                    let field = field.get_or_insert_with(|| self.battle_field(battle));
                    let Some((next, goal)) = self.next_held_target(id, field) else {
                        break;
                    };
                    // A hit during this volley just killed the old target.
                    // A weapon can be ready on arrival but cannot fire the
                    // remaining blows of this round across the walk.
                    self.replace_target(battle, id, next, goal, &mut member);
                    if member.from > now {
                        break;
                    }
                    target = next;
                }
                // A single volley cannot switch targets mid-flight. Only
                // estimate the overkill boundary for multiple banked rounds.
                let dealt = if blows == 1 {
                    1
                } else {
                    let Some(quarters) = self.held_blow(id, target).filter(|&q| q > 0) else {
                        break;
                    };
                    let left = self.quarters_left(target);
                    blows
                        .min(left.div_ceil(quarters * strength))
                        .clamp(1, u64::from(u16::MAX) / strength)
                };
                let strikes = dealt * strength;
                self.held_strike(id, target, strikes as u16, changed);
                self.combat.held.blows += strikes;
                blows -= dealt;
            }
        }
    }

    /// `Some(true)` to keep holding `id`, `Some(false)` to return it to
    /// detail, `None` when it is dead or gone.
    fn stays_held(&mut self, id: EntityId, battle: u64) -> Option<bool> {
        let Some(&index) = self.lookup.get(&id) else {
            // A building stays until it is razed.
            return self.spot(id).map(|_| true);
        };
        let unit = self.units[index].state;
        if unit.hp == 0 {
            return None;
        }
        if self.embarked(id) {
            return Some(false);
        }
        let ordered = self.units[index].order.is_some() || unit.moving || unit.planning;
        let Some(attacker) = self.combat.attackers.get(&id).copied() else {
            // A held target walks off when it takes an order.
            return Some(!ordered);
        };
        let target_alive = self.spot(attacker.target).is_some();
        let target_here = self.combat.held.members.get(&attacker.target) == Some(&battle);
        if target_alive && !target_here {
            // Ordered onto something outside the battle.
            return Some(false);
        }
        if ordered {
            self.stop_movement(index);
        }
        Some(true)
    }

    fn forget_member(&mut self, battle: u64, id: EntityId) {
        self.combat.held.members.remove(&id);
        if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
            entry.members.remove(&id);
        }
    }

    /// The fighter's own target, when it lives and is held by this battle.
    fn own_held_target(&self, id: EntityId, battle: u64) -> Own {
        let attacker = self.combat.attackers.get(&id);
        if let Some(a) = attacker
            && self.spot(a.target).is_some()
            && self.combat.held.members.get(&a.target) == Some(&battle)
        {
            // A new wall or a changed order can separate two members in
            // the same battle. Release the attacker to find its own route.
            return if self
                .unit(id)
                .and_then(|u| self.held_goal(&u, a.target))
                .is_some()
            {
                Own::Target(a.target)
            } else {
                Own::None
            };
        }
        match self.unit(id) {
            Some(unit) if attacker.is_some() || unit.hp == 0 => Own::Lost,
            _ => Own::None,
        }
    }

    /// The nearest living enemy member for a fighter whose own target is
    /// gone, and its position. A blocked approach goes back to navigation.
    fn next_held_target(
        &self,
        id: EntityId,
        field: &super::field::Field,
    ) -> Option<(EntityId, Goal)> {
        let unit = self.unit(id)?;
        let next = self.field_enemy(field, unit.player, unit.position, unit.kind.is_ram())?;
        let goal = self.held_goal(&unit, next)?;
        Some((next, goal))
    }

    fn replace_target(
        &mut self,
        battle: u64,
        id: EntityId,
        next: EntityId,
        goal: Goal,
        member: &mut Member,
    ) {
        let Some(unit) = self.unit(id) else { return };
        let stats = self.unit_state_stats(&unit);
        let (_, range) = self.native_attack_ranges(unit.player, &stats);
        let former = self
            .combat
            .attackers
            .get(&id)
            .and_then(|a| self.unit(a.target));
        // A held fighter stays on the map where it entered the battle.
        // Count the approach it has already paid to its old opponent. A
        // nearby replacement at that contact costs no second march.
        let mut distance = goal.distance_squared(unit.position).isqrt();
        if distance > range
            && let Some(old) = former
        {
            let from = unit.position;
            let to = old.position;
            let length = Goal::Unit(to, 0).distance_squared(from).isqrt();
            if length > range {
                let contact = |a: i32, b: i32| b - (i64::from(b - a) * range / length) as i32;
                let at = aoe_core::WorldPosition::new(contact(from.x, to.x), contact(from.y, to.y));
                distance = goal.distance_squared(at).isqrt();
            }
        }
        let walk = self.closing_ticks(&unit, next, distance, range);
        if walk > 0 {
            let start = former
                .and_then(|u| u.death_tick)
                .map_or(member.from, |t| t.0.max(member.from));
            let arrival = start.saturating_add(walk);
            let period = u64::from(self.attack_period_ticks(stats.attack_period_centiseconds));
            member.charge = member
                .charge
                .saturating_add(arrival - member.from)
                .min(period);
            member.from = arrival;
        }
        if unit.hp == 0 {
            return;
        }
        if let Some(a) = self.combat.attackers.get_mut(&id) {
            a.target = next;
            a.goal_tile = Some(goal.centre().tile_floor());
            a.far = None;
            a.in_reach_since = None;
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.attack_target = Some(next);
            }
            if member.from > self.tick.0
                && let Some(entry) = self.combat.held.battles.get_mut(&battle)
            {
                entry.members.insert(id, *member);
            }
        }
    }
}

/// Whether a fighter still has the enemy it fought last round.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Own {
    Target(EntityId),
    Lost,
    /// A target only, or an attacker that needs a route outside the battle.
    None,
}

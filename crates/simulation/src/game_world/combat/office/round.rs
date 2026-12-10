//! One round of a held battle: members that left go back to detail, each
//! fighter turns its banked weapon time into blows on its target, and a
//! battle with nobody left to strike ends.
use super::{Member, ROUND_TICKS};
use crate::GameWorld;
use aoe_core::EntityId;

impl GameWorld {
    pub(super) fn resolve_due_rounds(&mut self, changed: &mut Vec<EntityId>) {
        let period = self.config.ticks(ROUND_TICKS);
        let now = self.tick.0;
        let due: Vec<u64> = self
            .combat
            .held
            .battles
            .keys()
            .copied()
            .filter(|&battle| (now + battle).is_multiple_of(period))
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
        let mut strikes = Vec::new();
        for (id, mut member) in kept {
            let Some(target) = self.held_target(id, battle) else {
                continue;
            };
            if now < member.from {
                // Still walking into reach: its banked time waits.
                strikes.push((id, target, 0));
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
            strikes.push((id, target, blows));
        }
        if strikes.is_empty() {
            self.dissolve_battle(battle, changed);
            return;
        }
        for (id, mut target, mut blows) in strikes {
            while blows > 0 {
                if self.spot(target).is_none() {
                    match self.held_target(id, battle) {
                        Some(next) => target = next,
                        None => break,
                    }
                }
                let Some(quarters) = self.held_blow(id, target).filter(|&q| q > 0) else {
                    break;
                };
                let left = self.quarters_left(target);
                let dealt = blows
                    .min(left.div_ceil(quarters))
                    .clamp(1, u64::from(u16::MAX));
                self.held_strike(id, target, dealt as u16, changed);
                self.combat.held.blows += dealt;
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

    /// The fighter's target in this battle, retargeted to the nearest living
    /// enemy member when its own is dead. `None` when it has no attack order
    /// or no enemy is left.
    fn held_target(&mut self, id: EntityId, battle: u64) -> Option<EntityId> {
        let attacker = self.combat.attackers.get(&id).copied();
        if let Some(a) = attacker
            && self.spot(a.target).is_some()
            && self.combat.held.members.get(&a.target) == Some(&battle)
        {
            return Some(a.target);
        }
        let unit = self.unit(id)?;
        if attacker.is_none() && unit.hp > 0 {
            return None;
        }
        let members: Vec<EntityId> = self
            .combat
            .held
            .battles
            .get(&battle)?
            .members
            .keys()
            .copied()
            .collect();
        let ram = unit.kind.is_ram();
        let next = self.nearest_enemy(unit.player, unit.position, &members, ram)?;
        let goal_tile = self
            .attack_goal(next, unit.player)
            .map(|goal| goal.centre().tile_floor());
        if unit.hp > 0
            && let Some(a) = self.combat.attackers.get_mut(&id)
        {
            a.target = next;
            a.goal_tile = goal_tile;
            a.far = None;
            a.in_reach_since = None;
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.attack_target = Some(next);
            }
        }
        Some(next)
    }
}

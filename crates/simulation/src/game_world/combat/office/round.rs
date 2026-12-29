//! One round of a held battle: members that left go back to detail, each
//! fighter turns its banked weapon time into blows on its target, and a
//! battle with nobody left to strike ends.
use super::walk::{Way, towards};
use super::{Member, ROUND_TICKS};
use crate::GameWorld;
use crate::game_world::combat::tick::Goal;
use aoe_core::EntityId;

/// Whom a fighter strikes, and the goal of its walk when that enemy is new.
pub(super) type Pick = (EntityId, Option<Goal>);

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
                Some(true) => kept.push((id, self.start_clock(id, member))),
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
        let own =
            crate::game_world::parallel::scan(&kept, |&(id, _)| world.own_held_target(id, battle));
        // A current target is already an answer. Only fighters that lost
        // theirs need to search the field. Keep their original places for
        // the ordered application below.
        let mut lost = Vec::new();
        let mut picks: Vec<_> = own
            .into_iter()
            .enumerate()
            .map(|(index, own)| match own {
                Own::Target(target) => Some((target, None)),
                Own::Lost => {
                    lost.push(index);
                    None
                }
                Own::None => None,
            })
            .collect();
        let mut field = (!lost.is_empty()).then(|| world.battle_field(battle));
        if let Some(field) = &field {
            let found = crate::game_world::parallel::par_map_each(&lost, |&index| {
                let (target, goal) = world.next_held_target(kept[index].0, field)?;
                Some((target, Some(goal)))
            });
            for (index, target) in lost.into_iter().zip(found) {
                picks[index] = target;
            }
        }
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
        self.turn_on_strikers(&mut kept, &mut picks);
        let field = field.unwrap_or_else(|| self.battle_field(battle));
        let mut places = self.battle_places(&field);
        let striking = self.stand_beside(&field, &mut places, &kept, &mut picks);
        for (((id, mut member), pick), strength) in kept.into_iter().zip(picks).zip(striking) {
            let Some((target, goal)) = pick else {
                // He has nobody to strike: his clock stands.
                if let Some(entry) = self.combat.held.battles.get_mut(&battle)
                    && let Some(kept) = entry.members.get_mut(&id)
                {
                    kept.from = u64::MAX;
                }
                continue;
            };
            if let Some(goal) = goal {
                self.replace_target(battle, id, target, goal, &mut member);
            }
            if now < member.from {
                // Still walking into reach: its banked time waits.
                if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
                    entry.members.insert(id, member);
                }
                strikes.push((id, target, 0, 0, member));
                continue;
            }
            member.charge += now - member.from;
            member.from = now;
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let period = self.strike_period(&self.units[index].state);
            // Behind its comrades it stands with its weapon ready.
            let blows = if strength == 0 {
                member.charge = period;
                self.combat.held.waits += 1;
                0
            } else {
                let blows = member.charge / period;
                member.charge %= period;
                blows
            };
            if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
                entry.members.insert(id, member);
            }
            // `strength` is that of the file when the round starts. A
            // casualty later in this round already earned the same blows.
            strikes.push((id, target, blows, strength, member));
        }
        if strikes.is_empty() {
            self.dissolve_battle(battle, changed);
            return;
        }
        for (id, mut target, mut blows, mut strength, mut member) in strikes {
            while blows > 0 {
                if self.spot(target).is_none() {
                    let Some(unit) = self.unit(id) else { break };
                    // A file whose front man fell keeps the men it struck with.
                    let men = strength.max(self.men(id));
                    let next = if self.hand_radius(&unit).is_some() {
                        self.open_enemy(&field, &mut places, &unit, men)
                    } else {
                        let next = self.next_held_target(id, &field);
                        next.map(|(next, goal)| (next, goal, men))
                    };
                    // A hit during this volley just killed the old target.
                    // The weapon that has not struck is ready on arrival but
                    // cannot fire the blows of this round across the walk.
                    let mut ready = member;
                    ready.charge = self.strike_period(&unit);
                    let Some((next, goal, placed)) = next else {
                        if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
                            entry.members.insert(id, ready);
                        }
                        break;
                    };
                    strength = placed;
                    self.replace_target(battle, id, next, goal, &mut ready);
                    member.way = ready.way;
                    if ready.from > now {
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

    /// A man who had nobody to strike starts his clock when he has, as one
    /// who joins: he walks to his enemy with his weapon as ready as it is,
    /// and saves up nothing from the time he stood idle.
    fn start_clock(&self, id: EntityId, member: Member) -> Member {
        if member.from == u64::MAX
            && let Some(a) = self.combat.attackers.get(&id)
            && let Some(&index) = self.lookup.get(&id)
        {
            return self.walk_in(index, a.target, &Default::default()).0;
        }
        member
    }

    /// Who is struck by hand on his way to another enemy turns on the one who
    /// strikes him, as a watched soldier fights the enemy in his reach first
    /// (`acquisition/contact.rs`). He stays where he has come to by then. Who
    /// was ordered onto one enemy goes on to him.
    fn turn_on_strikers(&mut self, kept: &mut [(EntityId, Member)], picks: &mut [Option<Pick>]) {
        let now = self.tick.0;
        let mut strikers = std::collections::BTreeMap::new();
        for (&(id, member), pick) in kept.iter().zip(&*picks) {
            if let &Some((target, None)) = pick
                && member.from <= now
                && self
                    .unit(id)
                    .is_some_and(|u| self.strikes_by_hand(&u, &member))
            {
                let first = strikers.entry(target).or_insert((member.from, id));
                *first = (*first).min((member.from, id));
            }
        }
        for ((id, member), pick) in kept.iter_mut().zip(picks) {
            if member.from <= now || pick.is_none() {
                continue;
            }
            let id = *id;
            let (Some(&(_, by)), Some(unit)) = (strikers.get(&id), self.unit(id)) else {
                continue;
            };
            if self.hand_radius(&unit).is_none() || self.held_goal(&unit, by).is_none() {
                continue;
            }
            let at = self.reached(&unit, member, now);
            let Some(a) = self.combat.attackers.get_mut(&id) else {
                continue;
            };
            if a.origin.is_none() && a.resume.is_none() {
                continue;
            }
            a.target = by;
            a.goal_tile = None;
            a.far = None;
            a.in_reach_since = None;
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.attack_target = Some(by);
            }
            member.from = now;
            member.way = Way::none(at);
            *pick = Some((by, None));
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

    /// Peace lands between rounds. Give back this fighter's weapon clock
    /// before the order disappears, leaving other opponents in the battle.
    pub(in crate::game_world) fn release_held_attacker(
        &mut self,
        id: EntityId,
        changed: &mut Vec<EntityId>,
    ) {
        let held = &self.combat.held;
        if let Some(&battle) = held.members.get(&id)
            && let Some(&member) = held.battles.get(&battle).and_then(|b| b.members.get(&id))
        {
            self.forget_member(battle, id);
            self.release_member(id, member, self.tick.0, changed);
            if self.combat.held.battles[&battle].members.is_empty() {
                self.dissolve_battle(battle, changed);
            }
        }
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
        let at = field.stands(&unit);
        let next = self.field_enemy(field, unit.player, at, unit.kind.is_ram())?;
        let goal = self.held_goal(&unit, next)?;
        Some((next, goal))
    }

    pub(super) fn replace_target(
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
        let last = self.combat.attackers.get(&id).copied();
        let former = last.and_then(|a| self.unit(a.target));
        // Both stay on the map where they entered the battle: the way is
        // from where he is by now to where his next enemy is met. One who
        // stands beside him already costs no second march.
        let now = self.tick.0;
        // A walker turns where he was when his enemy fell.
        let until = self.walk_ends(id, now);
        let walking = member.from > until;
        let at = self.reached(&unit, member, now);
        let met = self.met(id, next, goal);
        let distance = met.distance_squared(at).isqrt();
        let walk = self.closing_ticks(&unit, next, distance, range);
        let own = self.own_way(&unit, next, distance, range);
        member.way = Way {
            out: at,
            stands: towards(at, met.centre(), own),
        };
        if walk > 0 || walking {
            // He turns when his enemy falls. One who leaves a living enemy or
            // a house that stands turns as he arrives, or now if he has been
            // there since the last round.
            let round = self.config.ticks(ROUND_TICKS);
            let stands = last.is_some_and(|a| self.spot(a.target).is_some());
            let start = match former.and_then(|u| u.death_tick) {
                _ if walking => until,
                Some(fell) => fell.0.max(member.from),
                None if stands && member.from + round <= now => now,
                None => member.from,
            };
            let arrival = start.saturating_add(walk);
            let period = self.strike_period(&unit);
            // Its weapon readies on the way: less of it on a shorter way.
            member.charge = member
                .charge
                .saturating_add(arrival)
                .saturating_sub(member.from)
                .min(period);
            member.from = arrival;
        }
        if unit.hp == 0 {
            return;
        }
        if let Some(a) = self.combat.attackers.get_mut(&id) {
            a.target = next;
            // Nobody ordered him onto this house: he may leave it for a man.
            if matches!(goal, Goal::Building(_)) {
                a.origin.get_or_insert(unit.position);
            }
            a.goal_tile = Some(goal.centre().tile_floor());
            a.far = None;
            a.in_reach_since = None;
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.attack_target = Some(next);
            }
            if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
                if member.from > self.tick.0 {
                    entry.members.insert(id, *member);
                } else if let Some(kept) = entry.members.get_mut(&id) {
                    kept.way = member.way;
                }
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

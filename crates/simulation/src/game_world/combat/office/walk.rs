//! Where a held man is. He set out from one place toward another and arrives
//! at a tick: `reached` turns that into his position, for release, retarget,
//! death and whoever looks for him. On the map he stays where he joined until
//! his walk ends.
use super::Member;
use crate::GameWorld;
use crate::game_world::combat::tick::Goal;
use aoe_core::{EntityId, WorldPosition};

/// The way to the enemy a held man strikes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    /// Where he set out: where he turned from his last enemy.
    pub(super) out: WorldPosition,
    /// Where he stands once he has arrived.
    pub(super) stands: WorldPosition,
}

impl Way {
    pub(super) fn none(at: WorldPosition) -> Self {
        Self {
            out: at,
            stands: at,
        }
    }
}

/// The point `far` away from `from` on the line to `to`.
pub(super) fn towards(from: WorldPosition, to: WorldPosition, far: i64) -> WorldPosition {
    let length = Goal::Unit(to, 0).distance_squared(from).isqrt().max(1);
    along_line(from, to, far, length)
}

fn along_line(from: WorldPosition, to: WorldPosition, far: i64, length: i64) -> WorldPosition {
    let along = |a: i32, b: i32| a + (i64::from(b - a) * far / length) as i32;
    WorldPosition::new(along(from.x, to.x), along(from.y, to.y))
}

impl GameWorld {
    /// The tick until which `id` has walked by `now`: no further than when
    /// his enemy fell.
    pub(super) fn walk_ends(&self, id: EntityId, now: u64) -> u64 {
        let enemy = self.combat.attackers.get(&id).map(|a| a.target);
        let fell = enemy.and_then(|enemy| self.unit(enemy)?.death_tick);
        fell.map_or(now, |fell| fell.0.min(now))
    }

    /// Where `unit` is at `now`. A man whose clock stands is where the map
    /// shows him.
    pub(super) fn reached(
        &self,
        unit: &crate::GameUnit,
        member: &Member,
        now: u64,
    ) -> WorldPosition {
        if member.from == u64::MAX {
            return unit.position;
        }
        let way = member.way;
        if way.out == way.stands {
            return way.out;
        }
        // An enemy may have died before arrival. Only the effective clock
        // proves that the fighter has finished walking.
        let left = member.from.saturating_sub(self.walk_ends(unit.id, now));
        if left == 0 {
            return way.stands;
        }
        let whole = Goal::Unit(way.stands, 0).distance_squared(way.out).isqrt();
        let left = self.walked(unit, left);
        if left >= whole {
            return way.out;
        }
        along_line(way.stands, way.out, left, whole)
    }

    /// `goal` where `id` meets `enemy`. Who strikes a held man goes to where
    /// he stands once he has arrived, and whom he strikes himself to where he
    /// is by now.
    pub(super) fn met(&self, id: EntityId, enemy: EntityId, goal: Goal) -> Goal {
        let held = &self.combat.held;
        let battle = held.members.get(&enemy).and_then(|b| held.battles.get(b));
        let member = battle.and_then(|b| b.members.get(&enemy));
        let (Goal::Unit(_, radius), Some(member)) = (goal, member) else {
            return goal;
        };
        let Some(unit) = self.unit(enemy) else {
            return goal;
        };
        if member.from == u64::MAX {
            return goal;
        }
        let attacker = self.combat.attackers.get(&enemy);
        if attacker.is_some_and(|a| a.target == id) {
            Goal::Unit(self.reached(&unit, member, self.tick.0), radius)
        } else {
            Goal::Unit(member.way.stands, radius)
        }
    }

    /// Where `unit` set out in a battle and how far it has come by now. Both
    /// are its place on the map as long as it walks nowhere.
    pub(super) fn come_from(&self, unit: &crate::GameUnit) -> (WorldPosition, WorldPosition) {
        let held = &self.combat.held;
        let battle = held.members.get(&unit.id).and_then(|b| held.battles.get(b));
        let member = battle.and_then(|b| b.members.get(&unit.id));
        match member {
            Some(m) if m.from != u64::MAX => (m.way.out, self.reached(unit, m, self.tick.0)),
            _ => (unit.position, unit.position),
        }
    }

    /// Nobody jumps before a person's eyes: each man of this battle is let
    /// go where he stands on the map.
    pub(super) fn hold_ground(&mut self, battle: u64) {
        let Some(entry) = self.combat.held.battles.get_mut(&battle) else {
            return;
        };
        for (id, member) in &mut entry.members {
            if let Some(&index) = self.lookup.get(id) {
                member.way = Way::none(self.units[index].state.position);
            }
        }
    }

    pub(in crate::game_world) fn is_held(&self, id: EntityId) -> bool {
        self.combat.held.members.contains_key(&id)
    }

    /// A held man's walk ends before his battle does: he loses his attack, is
    /// ordered away, dies, or the house he walks at falls. He is put where he
    /// has walked to, and walks anew from there.
    pub(in crate::game_world) fn halt_held(&mut self, id: EntityId) {
        let held = &self.combat.held;
        let Some(&battle) = held.members.get(&id) else {
            return;
        };
        let member = held.battles.get(&battle).and_then(|b| b.members.get(&id));
        let (Some(&member), Some(&index)) = (member, self.lookup.get(&id)) else {
            return;
        };
        if !self.combat.attackers.contains_key(&id) {
            return;
        }
        // His weapon keeps the time it has banked, and what has passed since
        // the last round.
        if member.from <= self.tick.0 {
            let period = self.strike_period(&self.units[index].state);
            let banked = member.charge + (self.tick.0 - member.from);
            self.set_weapon_cooldown(index, period.saturating_sub(banked));
        }
        self.stand_where_come(index, &member, self.tick.0);
        let at = self.units[index].state.position;
        if let Some(entry) = self.combat.held.battles.get_mut(&battle)
            && let Some(kept) = entry.members.get_mut(&id)
        {
            kept.way = Way::none(at);
            kept.from = u64::MAX;
        }
    }

    /// Halts the held men who walk at `building`.
    pub(in crate::game_world) fn halt_held_at(&mut self, building: EntityId) {
        let held = &self.combat.held;
        let battle = held.members.get(&building);
        let Some(entry) = battle.and_then(|b| held.battles.get(b)) else {
            return;
        };
        let attackers = &self.combat.attackers;
        let men: Vec<_> = entry
            .members
            .keys()
            .copied()
            .filter(|id| attackers.get(id).is_some_and(|a| a.target == building))
            .collect();
        for id in men {
            self.halt_held(id);
        }
    }

    /// Puts a man where he has walked to in his battle, or as far along as
    /// there is room for him. One with a move order keeps the place his route
    /// was measured from.
    pub(super) fn stand_where_come(&mut self, index: usize, member: &Member, now: u64) {
        let stored = &self.units[index];
        let unit = stored.state;
        if member.from == u64::MAX
            || stored.order.is_some()
            || unit.moving
            || unit.planning
            || self.embarked(unit.id)
        {
            return;
        }
        let come = self.reached(&unit, member, now);
        if come == unit.position {
            return;
        }
        let whole = Goal::Unit(come, 0).distance_squared(unit.position).isqrt();
        let pitch = i64::from(2 * unit.kind.collision_radius() + 8);
        let free = (0..)
            .map(|back| whole - back * pitch)
            .take_while(|&far| far > 0)
            .map(|far| along_line(unit.position, come, far, whole))
            .find(|&at| {
                !self.local_position_occupied(index, at)
                    && self.interaction_static_clear(unit.kind, at)
                    && self.open_approach(unit.kind, unit.position, Goal::Unit(at, 0), 0)
            });
        let Some(at) = free else { return };
        let state = &mut self.units[index].state;
        state.position = at;
        state.previous_position = at;
        let after = *state;
        self.track_unit_step(unit.id, unit.position.tile_floor(), &after);
        if unit.position.tile_floor() != at.tile_floor() {
            self.update_unit_vision(unit.id);
        }
    }
}

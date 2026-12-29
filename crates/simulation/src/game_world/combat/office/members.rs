//! What a held battle may hold: units, and buildings as targets (sieges).
use super::CONTACT_TILES;
use crate::GameWorld;
use crate::game_world::combat::tick::Goal;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, TileRect, WorldPosition};

impl super::Member {
    /// Ticks he still has to walk at `now`; none when his clock stands.
    pub(super) fn left(&self, now: u64) -> u64 {
        if self.from == u64::MAX {
            0
        } else {
            self.from.saturating_sub(now)
        }
    }
}

/// Where a member stands and whose it is.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub(super) player: PlayerId,
    /// Its tile, or its footprint's centre tile.
    pub(super) at: TileCoord,
    pub(super) building: bool,
}

impl GameWorld {
    /// A living unit, or a building that can be damaged.
    pub(super) fn spot(&self, id: EntityId) -> Option<Spot> {
        if let Some(u) = self.unit(id) {
            return (u.hp > 0).then_some(Spot {
                player: u.player,
                at: u.position.tile_floor(),
                building: false,
            });
        }
        let b = self
            .building(id)
            .filter(|b| b.hp > 0 && !b.is_unstarted())?;
        Some(Spot {
            player: b.player,
            at: Goal::Building(b.footprint).centre().tile_floor(),
            building: true,
        })
    }

    /// Hit points left in quarters, for a blow that must not overkill.
    pub(super) fn quarters_left(&self, id: EntityId) -> u64 {
        let hp = self
            .unit(id)
            .map(|u| u.hp)
            .or_else(|| self.building(id).map(|b| b.hp))
            .unwrap_or(0);
        let quarter = self
            .combat
            .hp_quarters
            .get(id.0 as usize)
            .copied()
            .unwrap_or(0);
        let body = u64::from(hp) * 4 + u64::from(quarter);
        let file = self.ranks.get(id);
        if file.is_empty() {
            return body;
        }
        let Some(head) = self.unit(id) else {
            return body;
        };
        body + file
            .iter()
            .map(|s| {
                u64::from(head.max_hp.saturating_sub(s.wounds).max(1)) * 4
                    + u64::from(self.combat.hp_quarters[s.id.0 as usize])
            })
            .sum::<u64>()
    }

    /// An attack is folded once it is a fight, not a chase: the target
    /// stands (a building, or a unit already held or without an order) and
    /// the attacker is within `CONTACT_TILES` of its reach. Folding
    /// approaches and chases stopped marchers again and again as they left
    /// and rejoined (#1519 game score).
    pub(super) fn in_contact(&self, id: EntityId, target: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let standing = self.combat.held.holds(target)
            || match self.lookup.get(&target) {
                Some(&victim) => {
                    let v = &self.units[victim];
                    (v.order.is_none() && !v.state.moving && !v.state.planning)
                        || v.state.attack_target == Some(id)
                        || (v.state.attack_target.is_none()
                            && v.state.stance == aoe_core::CombatStance::Aggressive
                            && held_weapon(v.state.kind)
                            && v.state.kind != crate::UnitKind::Villager
                            && self.offensive_continuation(target).is_some())
                }
                None => self.spot(target).is_some_and(|s| s.building),
            };
        standing && self.held_goal(&self.units[index].state, target).is_some()
    }

    /// The same approach must be possible for a clash, an individual order
    /// and a replacement in a merged battle. Sharing a battle is not proof
    /// of contact. Leave a detour or a distant chase to ordinary movement.
    /// Two of a battle are as near as they have come to each other by now,
    /// however far apart they entered it. On the map each still stands where
    /// he entered, so what is built across his way parts them.
    pub(super) fn held_goal(&self, unit: &crate::GameUnit, target: EntityId) -> Option<Goal> {
        let goal = self.attack_goal(target, unit.player)?;
        let (_, range) = self.native_attack_ranges(unit.player, &self.unit_state_stats(unit));
        let (out, start) = self.come_from(unit);
        let met = self.met(unit.id, target, goal);
        let distance = met.distance_squared(start);
        let close = range + i64::from(CONTACT_TILES * FIXED_SUBUNITS_PER_TILE);
        if distance > close * close
            && (unit.kind.is_naval()
                || distance > (range + 12 * i64::from(FIXED_SUBUNITS_PER_TILE)).pow(2)
                || !self.holdable(unit.id)
                || !self.holdable(target))
        {
            return None;
        }
        // A far chase was rejected above. Only a fighter already marching
        // inside a battle has a first leg to check for new obstructions.
        if out != start && !self.open_approach(unit.kind, out, Goal::Unit(start, 0), 0) {
            return None;
        }
        (distance <= range * range || self.open_approach(unit.kind, start, met, range))
            .then_some(goal)
    }

    /// The office can account for an autonomous fighter's final approach
    /// as time on foot when a straight walk to reach is clear. A chase,
    /// blocked walk or order from a person stays in detailed combat.
    pub(super) fn open_approach(
        &self,
        kind: crate::UnitKind,
        start: WorldPosition,
        goal: Goal,
        range: i64,
    ) -> bool {
        let end = goal.centre();
        let delta = (i64::from(end.x - start.x), i64::from(end.y - start.y));
        let steps = 1 + delta.0.abs().max(delta.1.abs()) * 4 / i64::from(FIXED_SUBUNITS_PER_TILE);
        let mut last = start.tile_floor();
        for k in 1..=steps {
            let at = WorldPosition::new(
                start.x + (k * delta.0 / steps) as i32,
                start.y + (k * delta.1 / steps) as i32,
            );
            let tile = at.tile_floor();
            if tile != last {
                if !self.building_step_clear(last, tile)
                    || !matches!(self.unit_step_clear(kind, last, tile), Ok(true))
                {
                    return false;
                }
                last = tile;
            }
            if goal.distance_squared(at) <= range * range {
                return true;
            }
        }
        false
    }

    /// `goal` where `id` meets `enemy`. A held man stays on the map where he
    /// entered the battle: who strikes him goes to where he stands once he
    /// has arrived, and whom he strikes himself to where he is by now.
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
        let attacker = self.combat.attackers.get(&enemy);
        let left = if attacker.is_some_and(|a| a.target == id) {
            member.left(self.tick.0)
        } else {
            0
        };
        Goal::Unit(self.come_to(&unit, member.way, left), radius)
    }

    /// Where `unit` set out in a battle and how far it has come by now. Both
    /// are its place on the map as long as it is in none.
    fn come_from(&self, unit: &crate::GameUnit) -> (WorldPosition, WorldPosition) {
        let held = &self.combat.held;
        let battle = held.members.get(&unit.id).and_then(|b| held.battles.get(b));
        let member = battle.and_then(|b| b.members.get(&unit.id));
        member.map_or((unit.position, unit.position), |m| {
            let left = m.left(self.tick.0);
            (m.way.out, self.come_to(unit, m.way, left))
        })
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

    /// Puts a man who leaves his battle where he has walked to in it, or as
    /// far along as there is room for him. One with a move order keeps the
    /// place his route was measured from, and one who never set out has not
    /// walked: he may since have stepped aside.
    pub(super) fn stand_where_come(&mut self, index: usize, member: &super::Member, now: u64) {
        let way = member.way;
        let stored = &self.units[index];
        let unit = stored.state;
        if way.out == way.stands && !self.combat.attackers.contains_key(&unit.id)
            || stored.order.is_some()
            || unit.moving
            || unit.planning
            || self.embarked(unit.id)
        {
            return;
        }
        // He walked no further than until his enemy fell.
        let enemy = self.combat.attackers.get(&unit.id).map(|a| a.target);
        let fell = enemy.and_then(|id| self.unit(id)?.death_tick);
        let left = member.left(fell.map_or(now, |fell| fell.0.min(now)));
        let come = self.come_to(&unit, way, left);
        if come == unit.position
            || !self.open_approach(unit.kind, unit.position, Goal::Unit(come, 0), 0)
        {
            return;
        }
        let whole = Goal::Unit(come, 0).distance_squared(unit.position).isqrt();
        let pitch = i64::from(2 * unit.kind.collision_radius() + 8);
        let free = (0..)
            .map(|back| whole - back * pitch)
            .take_while(|&far| far > 0)
            .map(|far| towards(unit.position, come, far))
            .find(|&at| {
                !self.local_position_occupied(index, at)
                    && self.interaction_static_clear(unit.kind, at)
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

    /// Where `unit` is on its `way`, with `left` ticks still to walk.
    pub(super) fn come_to(&self, unit: &crate::GameUnit, way: Way, left: u64) -> WorldPosition {
        let whole = Goal::Unit(way.stands, 0).distance_squared(way.out).isqrt();
        let left = self.walked(unit, left);
        if left >= whole {
            return way.out;
        }
        towards(way.stands, way.out, left)
    }

    /// How much nearer to each other `unit` and `target` have marched than
    /// their positions show, along the line between them: each his own part.
    pub(super) fn marched_closer(
        &self,
        unit: &crate::GameUnit,
        target: EntityId,
        strides: &std::collections::BTreeMap<EntityId, (i64, i64)>,
    ) -> (i64, i64) {
        let (mine, theirs) = (strides.get(&unit.id), strides.get(&target));
        if mine.is_none() && theirs.is_none() {
            return (0, 0);
        }
        let Some(enemy) = self.unit(target) else {
            return (0, 0);
        };
        let way = (
            i64::from(enemy.position.x - unit.position.x),
            i64::from(enemy.position.y - unit.position.y),
        );
        let length = (way.0 * way.0 + way.1 * way.1).isqrt().max(1);
        let along = |stride: Option<&(i64, i64)>| {
            let (x, y) = stride.copied().unwrap_or_default();
            (x * way.0 + y * way.1) / length
        };
        (along(mine), -along(theirs))
    }

    pub(super) fn closing_ticks(
        &self,
        unit: &crate::GameUnit,
        target: EntityId,
        distance: i64,
        range: i64,
    ) -> u64 {
        let (speed, per) = self.movement_speed(unit.kind, unit.player);
        // In a head-on encounter both close until the longer weapon
        // reaches. Only the shorter-range fighter walks the remaining gap.
        let gap = u64::try_from(distance - range).unwrap_or(0);
        let mut walk = gap.saturating_mul(per).checked_div(speed).unwrap_or(0);
        if gap > 0
            && self
                .combat
                .attackers
                .get(&target)
                .is_some_and(|a| a.target == unit.id)
            && let Some(other) = self.unit(target)
        {
            let (_, reach) =
                self.native_attack_ranges(other.player, &self.unit_state_stats(&other));
            let common = gap.min(u64::try_from(distance - reach).unwrap_or(0));
            let (towards, interval) = self.movement_speed(other.kind, other.player);
            let combined =
                u128::from(speed) * u128::from(interval) + u128::from(towards) * u128::from(per);
            let shared = (u128::from(common) * u128::from(per) * u128::from(interval))
                .checked_div(combined)
                .unwrap_or(0);
            walk = shared as u64 + ((gap - common) * per).checked_div(speed).unwrap_or(0);
        }
        walk
    }

    /// How far `unit` itself walks until it and `target`, `distance` apart,
    /// are in reach. Of two who march at each other each walks his own part.
    pub(super) fn own_way(
        &self,
        unit: &crate::GameUnit,
        target: EntityId,
        distance: i64,
        range: i64,
    ) -> i64 {
        let walk = self.closing_ticks(unit, target, distance, range);
        self.walked(unit, walk).min((distance - range).max(0))
    }

    /// How far `unit` walks in `ticks`.
    pub(super) fn walked(&self, unit: &crate::GameUnit, ticks: u64) -> i64 {
        let (speed, per) = self.movement_speed(unit.kind, unit.player);
        let far = ticks.saturating_mul(speed).checked_div(per).unwrap_or(0);
        i64::try_from(far).unwrap_or(i64::MAX)
    }

    pub(crate) fn field_approach_waiting(&self, id: EntityId) -> bool {
        self.agenda
            .due(crate::game_world::agenda::Phase::Mover, id)
            .is_some()
            && self.holdable(id)
            && self
                .combat
                .attackers
                .get(&id)
                .is_some_and(|a| self.holdable(a.target))
    }

    /// A player's own file can fight as a group until watched. Ordinary
    /// player units and buildings keep resolving individual encounters.
    pub(crate) fn holdable(&self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return self.building(id).is_some_and(|b| {
                b.hp > 0
                    && !b.is_unstarted()
                    && !self.vision.human_seats.contains(&b.player)
                    && !self.watched_rect(b.footprint)
            });
        };
        let unit = &self.units[index].state;
        unit.hp > 0
            && (!self.vision.human_seats.contains(&unit.player) || self.ranks.count(id) > 0)
            && !self.embarked(id)
            && !self.watched_tile(unit.position.tile_floor())
            && self.combat.attackers.get(&id).is_none_or(|a| {
                held_weapon(unit.kind) || (unit.kind.is_ram() && self.building(a.target).is_some())
            })
    }

    /// The member of `among` hostile to `player` that it would strike next:
    /// the nearest unit, else the nearest building. A ram strikes buildings
    /// only.
    pub(super) fn nearest_enemy(
        &self,
        player: PlayerId,
        at: WorldPosition,
        among: &[EntityId],
        ram: bool,
    ) -> Option<EntityId> {
        let tile = at.tile_floor();
        among
            .iter()
            .filter_map(|&id| Some((id, self.spot(id)?)))
            .filter(|(id, s)| {
                self.is_enemy(player, s.player) && (!ram || s.building) && !self.spy_hidden(*id)
            })
            .min_by_key(|&(id, s)| {
                let near = match self.unit(id) {
                    Some(u) => {
                        let (dx, dy) = (
                            i64::from(u.position.x - at.x),
                            i64::from(u.position.y - at.y),
                        );
                        dx * dx + dy * dy
                    }
                    None => {
                        let d = TileRect::from_xywh(s.at.x, s.at.y, 1, 1);
                        let (dx, dy) = (i64::from(d.min.x - tile.x), i64::from(d.min.y - tile.y));
                        (dx * dx + dy * dy) * i64::from(FIXED_SUBUNITS_PER_TILE).pow(2)
                    }
                };
                (s.building, near, id)
            })
            .map(|(id, _)| id)
    }
}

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
    let along = |a: i32, b: i32| a + (i64::from(b - a) * far / length) as i32;
    WorldPosition::new(along(from.x, to.x), along(from.y, to.y))
}

/// Units whose blow is one ordinary hit: no conversion, explosion, splash,
/// packing or siege weapon.
pub(crate) fn plain_weapon(kind: crate::UnitKind) -> bool {
    use crate::UnitKind as K;
    !(matches!(kind, K::Monk | K::Petard)
        || kind.is_demolition()
        || kind.is_siege()
        || kind.is_artillery()
        || kind.is_trebuchet()
        || kind.is_cannon_ship())
}

/// Units that may strike in a held battle: the ordinary blows of
/// `plain_weapon`, and the stone throwers whose splash a battle deals itself
/// (`damage/held_stone.rs`). Trebuchets and cannons stay in detail combat.
pub(crate) fn held_weapon(kind: crate::UnitKind) -> bool {
    use crate::UnitKind as K;
    plain_weapon(kind) || matches!(kind, K::Mangonel | K::Onager | K::SiegeOnager)
}

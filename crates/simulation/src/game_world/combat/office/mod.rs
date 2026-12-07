//! Office mode for fights (docs/hierarchy/spec.md section 6): hostile units
//! engaged where no person watches fight as one held battle.
//!
//! With a human seat, an attacker and its unit target that are both out of
//! every watched region (`visibility/views.rs`) are folded into a battle with
//! everyone already fighting them. Members are held where they stand: no
//! acquisition turn that matters, no approach, firing-position search,
//! projectile or per-tick attacker step. Once per round (`ROUND_TICKS`,
//! phased by battle) each fighter's banked weapon time becomes blows on its
//! target, dealt by the ordinary hit with the game's own attack, armour,
//! class bonuses, research and elevation (`damage/held.rs`), so deaths,
//! population, scores and statistics follow the detail path. A melee fighter
//! strikes only after the time it would need to walk into reach.
//!
//! A battle ends when one side is dead or has left (a member with a new move
//! order leaves), and dissolves at once when any part of it becomes watched.
//! Survivors resume detail combat where they stand with their orders and
//! their weapon cooldowns. Everything runs on the main thread in id order.
use crate::GameWorld;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, TileCoord, TileRect};
use std::collections::BTreeMap;

mod round;
#[cfg(test)]
mod tests;

/// Side of the square places a battle is keyed by, in tiles.
const PLACE_TILES: i32 = 16;

/// Tiles beyond its reach within which an attacker is in contact.
const CONTACT_TILES: i32 = 2;

/// Reference ticks between two clash tries of one refused group.
const CLASH_TICKS: u64 = 4;

/// Tiles around a group within which an enemy is met (`hold_group_clash`).
const CLASH_TILES: i32 = 8;

/// Reference ticks between two rounds of a held battle: one reference second.
pub(crate) const ROUND_TICKS: u64 = 20;

/// Held battles and their members. Never saved: a restored world folds its
/// fights again from the attack orders it restores.
#[derive(Debug, Default)]
pub(crate) struct Held {
    battles: BTreeMap<u64, Battle>,
    /// Each held unit's battle.
    members: BTreeMap<EntityId, u64>,
    /// The battle fought at each place (`PLACE_TILES` square).
    places: BTreeMap<(i32, i32), u64>,
    next: u64,
    /// Battles folded and dissolved since the world began; diagnostics only.
    pub(crate) folded: u64,
    pub(crate) dissolved: u64,
    /// Blows dealt by held battles since the world began; diagnostics only.
    pub(crate) blows: u64,
    /// Groups held through `hold_group_clash`; diagnostics only.
    pub(crate) group_clashes: u64,
}

impl Held {
    pub(crate) fn holds(&self, id: EntityId) -> bool {
        !self.members.is_empty() && self.members.contains_key(&id)
    }

    #[cfg(test)]
    pub(crate) fn battle_count(&self) -> usize {
        self.battles.len()
    }
}

#[derive(Debug)]
struct Battle {
    members: BTreeMap<EntityId, Member>,
    /// The tiles of its members, for the watch test.
    bounds: TileRect,
    /// The places it holds in `Held::places`.
    places: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, Debug)]
struct Member {
    /// The tick from which its weapon time banks: when it was held, or when
    /// it would have walked into reach of its target.
    from: u64,
    /// Ticks of weapon time banked toward its next blow.
    charge: u64,
}

impl GameWorld {
    /// The held-battle step of the combat phase: dissolve what became
    /// watched, fold new unwatched engagements, resolve the rounds due.
    pub(crate) fn advance_held_battles(&mut self, changed: &mut Vec<EntityId>) {
        if self.vision.human_seats.is_empty() {
            let all: Vec<_> = self.combat.held.battles.keys().copied().collect();
            for battle in all {
                self.dissolve_battle(battle, changed);
            }
            return;
        }
        let watched: Vec<_> = self
            .combat
            .held
            .battles
            .iter()
            .filter(|(_, battle)| self.watched_rect(battle.bounds))
            .map(|(&id, _)| id)
            .collect();
        for battle in watched {
            self.dissolve_battle(battle, changed);
        }
        let engaged: Vec<_> = self
            .combat
            .attackers
            .iter()
            .filter(|&(id, a)| {
                let held = &self.combat.held.members;
                (held.get(id).is_none() || held.get(id) != held.get(&a.target))
                    && self.in_contact(*id, a.target)
            })
            .map(|(&id, a)| (id, a.target))
            .collect();
        for (id, target) in engaged {
            self.hold_clash(&[id], &[target]);
        }
        self.resolve_due_rounds(changed);
    }

    /// Two hostile groups that meet where no person watches fight as one
    /// held battle (the entry point for unwatched armies, #1370). Idle or
    /// attack-moving soldiers of each side are given the nearest member of
    /// the other as their target; villagers and units under other orders are
    /// held as targets only. Returns false, changing nothing, when a member
    /// is watched, belongs to a human seat or cannot be held, or when no
    /// member of either side can strike the other.
    pub(crate) fn hold_clash(&mut self, side: &[EntityId], other: &[EntityId]) -> bool {
        if self.vision.human_seats.is_empty()
            || side.is_empty()
            || other.is_empty()
            || !side.iter().chain(other).all(|&id| self.holdable(id))
        {
            return false;
        }
        let (Some(a), Some(b)) = (self.unit(side[0]), self.unit(other[0])) else {
            return false;
        };
        if !self.is_enemy(a.player, b.player) {
            return false;
        }
        for (mine, theirs) in [(side, other), (other, side)] {
            for &id in mine {
                self.arm_for_clash(id, theirs);
            }
        }
        let fighting = |id: &EntityId| {
            self.combat
                .attackers
                .get(id)
                .is_some_and(|a| side.contains(&a.target) || other.contains(&a.target))
        };
        if !side.iter().chain(other).any(fighting) {
            return false;
        }
        // A clash joins the battles of its members and the battle already
        // fought at its place, so a melee of many duels is one battle.
        let places: Vec<_> = side
            .iter()
            .chain(other)
            .filter_map(|&id| self.unit(id).map(|u| place(u.position.tile_floor())))
            .collect();
        let mut battles: Vec<u64> = side
            .iter()
            .chain(other)
            .filter_map(|id| self.combat.held.members.get(id).copied())
            .chain(
                places
                    .iter()
                    .filter_map(|p| self.combat.held.places.get(p).copied()),
            )
            .collect();
        battles.sort_unstable();
        battles.dedup();
        let battle = match battles.first() {
            Some(&first) => first,
            None => {
                let at = self
                    .unit(side[0])
                    .map_or(TileCoord::new(0, 0), |u| u.position.tile_floor());
                let held = &mut self.combat.held;
                held.next += 1;
                held.folded += 1;
                let id = held.next;
                held.battles.insert(
                    id,
                    Battle {
                        members: BTreeMap::new(),
                        bounds: TileRect::from_xywh(at.x, at.y, 1, 1),
                        places: Vec::new(),
                    },
                );
                id
            }
        };
        for p in places {
            let held = &mut self.combat.held;
            if let std::collections::btree_map::Entry::Vacant(free) = held.places.entry(p) {
                free.insert(battle);
                if let Some(entry) = held.battles.get_mut(&battle) {
                    entry.places.push(p);
                }
            }
        }
        for &merged in battles.iter().skip(1) {
            if let Some(from) = self.combat.held.battles.remove(&merged) {
                for p in from.places {
                    self.combat.held.places.insert(p, battle);
                    if let Some(into) = self.combat.held.battles.get_mut(&battle) {
                        into.places.push(p);
                    }
                }
                for (&id, &member) in &from.members {
                    self.combat.held.members.insert(id, battle);
                    if let Some(into) = self.combat.held.battles.get_mut(&battle) {
                        into.members.insert(id, member);
                        into.bounds = union(into.bounds, from.bounds);
                    }
                }
            }
        }
        for &id in side.iter().chain(other) {
            if !self.combat.held.members.contains_key(&id) {
                self.join_battle(battle, id);
            }
        }
        true
    }

    /// An unwatched attack-moving group that has met an enemy: its members
    /// and the hostile units within `CLASH_TILES` of them fight as a held
    /// battle (called where a group's ride is refused for an enemy). False,
    /// changing nothing, when no enemy is that close or the clash cannot be
    /// held; the group then steers and fights unit by unit.
    pub(crate) fn hold_group_clash(&mut self, members: &[EntityId]) -> bool {
        let tiles: Vec<_> = members
            .iter()
            .filter_map(|&id| self.unit(id))
            .map(|u| (u.player, u.position.tile_floor()))
            .collect();
        let Some(&(player, at)) = tiles.first() else {
            return false;
        };
        let mut bounds = TileRect::from_xywh(at.x, at.y, 1, 1);
        for &(_, tile) in &tiles {
            bounds = union(bounds, TileRect::from_xywh(tile.x, tile.y, 1, 1));
        }
        // One query over the group's box, clipped to the map; then only the
        // enemies within `CLASH_TILES` of some member. A query per member on
        // every refused group doubled the late stage's group step (#1522).
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        let near = TileRect::new(
            TileCoord::new(
                (bounds.min.x - CLASH_TILES).max(0),
                (bounds.min.y - CLASH_TILES).max(0),
            ),
            TileCoord::new(
                (bounds.max.x + CLASH_TILES).min(width),
                (bounds.max.y + CLASH_TILES).min(height),
            ),
        );
        let enemies: Vec<EntityId> = self
            .query(near)
            .0
            .into_iter()
            .filter(|u| u.hp > 0 && self.is_enemy(player, u.player))
            .filter(|u| {
                let e = u.position.tile_floor();
                tiles.iter().any(|&(_, m)| {
                    (e.x - m.x).abs() <= CLASH_TILES && (e.y - m.y).abs() <= CLASH_TILES
                })
            })
            .map(|u| u.id)
            .collect();
        let held = !enemies.is_empty() && self.hold_clash(members, &enemies);
        self.combat.held.group_clashes += u64::from(held);
        held
    }

    /// Whether `leader`'s group tries a clash this tick: one tick in
    /// `CLASH_TICKS` reference ticks, phased by leader. A refused ride is
    /// re-decided every tick; the clash need not be.
    pub(crate) fn clash_turn(&self, leader: EntityId) -> bool {
        (self.tick.0 + u64::from(leader.0)).is_multiple_of(self.config.ticks(CLASH_TICKS))
    }

    /// Held battles folded and groups held through `hold_group_clash` since
    /// the world began, for the game score.
    pub fn held_battle_totals(&self) -> (u64, u64) {
        (self.combat.held.folded, self.combat.held.group_clashes)
    }

    /// An attack is folded once it is a fight, not a chase: the target
    /// stands (or is already held) and the attacker is within
    /// `CONTACT_TILES` of its reach. Folding approaches and chases stopped
    /// marchers again and again as they left and rejoined (#1519 game score).
    fn in_contact(&self, id: EntityId, target: EntityId) -> bool {
        let (Some(&index), Some(&victim)) = (self.lookup.get(&id), self.lookup.get(&target)) else {
            return false;
        };
        let standing = self.combat.held.holds(target) || {
            let v = &self.units[victim];
            v.order.is_none() && !v.state.moving && !v.state.planning
        };
        let unit = &self.units[index].state;
        standing
            && self.attack_goal(target, unit.player).is_some_and(|goal| {
                let (_, range) =
                    self.native_attack_ranges(unit.player, &self.unit_state_stats(unit));
                let reach = range + i64::from(CONTACT_TILES * FIXED_SUBUNITS_PER_TILE);
                goal.distance_squared(unit.position) <= reach * reach
            })
    }

    /// Alive on land or water, not carried, not a human's, not watched.
    fn holdable(&self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let unit = &self.units[index].state;
        unit.hp > 0
            && !self.vision.human_seats.contains(&unit.player)
            && !self.embarked(id)
            && !self.watched_tile(unit.position.tile_floor())
            && (!self.combat.attackers.contains_key(&id) || plain_weapon(unit.kind))
    }

    /// Gives an idle or attack-moving soldier the nearest of `enemies`.
    fn arm_for_clash(&mut self, id: EntityId, enemies: &[EntityId]) {
        let Some(unit) = self.unit(id) else {
            return;
        };
        let ready = self.stands_idle(&unit)
            || self.combat.resuming.contains_key(&id)
            || self.offensive_continuation(id).is_some();
        if self.combat.attackers.contains_key(&id)
            || !ready
            || unit.kind == crate::UnitKind::Villager
            || !plain_weapon(unit.kind)
            || unit.stance == aoe_core::CombatStance::NoAttack
            || super::unit_combat(unit.kind).attack == 0
        {
            return;
        }
        if let Some(target) = self.nearest_enemy(unit.player, unit.position, enemies) {
            self.begin_autonomous_attack(id, target, unit.position);
        }
    }

    /// The living unit of `among` hostile to `player` closest to `at`.
    fn nearest_enemy(
        &self,
        player: aoe_core::PlayerId,
        at: aoe_core::WorldPosition,
        among: &[EntityId],
    ) -> Option<EntityId> {
        among
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|u| u.hp > 0 && self.is_enemy(player, u.player))
            .min_by_key(|u| {
                let (dx, dy) = (
                    i64::from(u.position.x - at.x),
                    i64::from(u.position.y - at.y),
                );
                (dx * dx + dy * dy, u.id)
            })
            .map(|u| u.id)
    }

    fn join_battle(&mut self, battle: u64, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let now = self.tick.0;
        let unit = self.units[index].state;
        let mut member = Member {
            from: now,
            charge: 0,
        };
        if let Some(attacker) = self.combat.attackers.get(&id).copied() {
            if self.units[index].order.is_some() || unit.moving || unit.planning {
                self.stop_movement(index);
            }
            let stats = self.unit_state_stats(&unit);
            let (_, range) = self.native_attack_ranges(unit.player, &stats);
            let distance = self
                .attack_goal(attacker.target, unit.player)
                .map_or(0, |goal| goal.distance_squared(unit.position).isqrt());
            let (speed, per) = self.movement_speed(unit.kind, unit.player);
            let walk = u64::try_from(distance - range)
                .unwrap_or(0)
                .saturating_mul(per)
                .checked_div(speed)
                .unwrap_or(0);
            member.from = now + walk;
            let period = u64::from(self.attack_period_ticks(stats.attack_period_centiseconds));
            let ready = self.weapon_ready_tick(index);
            member.charge = period.saturating_sub(ready.saturating_sub(member.from));
        }
        let held = &mut self.combat.held;
        held.members.insert(id, battle);
        if let Some(entry) = held.battles.get_mut(&battle) {
            let tile = unit.position.tile_floor();
            entry.bounds = union(entry.bounds, TileRect::from_xywh(tile.x, tile.y, 1, 1));
            entry.members.insert(id, member);
        }
    }

    /// Returns a battle's members to detail combat where they stand, with the
    /// weapon time they had banked.
    pub(crate) fn dissolve_battle(&mut self, battle: u64, changed: &mut Vec<EntityId>) {
        let Some(entry) = self.combat.held.battles.remove(&battle) else {
            return;
        };
        for p in &entry.places {
            self.combat.held.places.remove(p);
        }
        self.combat.held.dissolved += 1;
        let now = self.tick.0;
        for (id, member) in entry.members {
            self.release_member(id, member, now, changed);
        }
    }

    fn release_member(
        &mut self,
        id: EntityId,
        member: Member,
        now: u64,
        changed: &mut Vec<EntityId>,
    ) {
        self.combat.held.members.remove(&id);
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let unit = self.units[index].state;
        if unit.hp == 0 {
            return;
        }
        if self.combat.attackers.contains_key(&id) && member.from <= now {
            let stats = self.unit_state_stats(&unit);
            let period = u64::from(self.attack_period_ticks(stats.attack_period_centiseconds));
            self.set_weapon_cooldown(index, period.saturating_sub(member.charge));
        }
        if let Some(attacker) = self.combat.attackers.get_mut(&id) {
            attacker.repath_tick = now;
        }
        self.combat.quiet.wake(id);
        changed.push(id);
    }
}

/// Units whose blow is one ordinary hit: no conversion, explosion, splash,
/// packing or siege weapon.
fn plain_weapon(kind: crate::UnitKind) -> bool {
    use crate::UnitKind as K;
    !(matches!(kind, K::Monk | K::Petard)
        || kind.is_demolition()
        || kind.is_siege()
        || kind.is_artillery()
        || kind.is_trebuchet()
        || kind.is_cannon_ship())
}

fn place(tile: TileCoord) -> (i32, i32) {
    (
        tile.x.div_euclid(PLACE_TILES),
        tile.y.div_euclid(PLACE_TILES),
    )
}

fn union(a: TileRect, b: TileRect) -> TileRect {
    TileRect::new(
        TileCoord::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
        TileCoord::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
    )
}

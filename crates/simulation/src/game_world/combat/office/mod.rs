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
//! strikes only after the time it would need to walk into reach, and only
//! while there is ground for it beside its enemy (`places`).
//!
//! A battle ends when one side is dead or has left (a member with a new move
//! order leaves), and dissolves at once when any part of it becomes watched.
//! Survivors resume detail combat with their orders and weapon cooldowns:
//! where they stand when a person looks, else where they have walked to. Workers read the round together. The main thread
//! applies target changes and strikes in member ID order.
use crate::GameWorld;
use crate::game_world::IdMap;
use crate::game_world::combat::tick::Goal;
use aoe_core::{EntityId, TileCoord, TileRect};
use std::collections::BTreeMap;

mod clash;
mod field;
mod members;
mod memory;
mod muster;
mod places;
mod round;
mod snapshot;
pub(crate) use members::plain_weapon;
use members::{Way, held_weapon};
use muster::Muster;
#[cfg(test)]
mod tests;

/// Side of the square places a battle is keyed by, in tiles.
const PLACE_TILES: i32 = 16;

/// Tiles beyond its reach within which an attacker is in contact.
const CONTACT_TILES: i32 = 2;

/// Reference ticks between two clash tries of one refused group.
const CLASH_TICKS: u64 = 4;

/// Tiles around a group within which an enemy is met (`hold_group_clash`).
pub(crate) const CLASH_TILES: i32 = 8;

/// Reference ticks between two rounds of a held battle: one reference second.
pub(crate) const ROUND_TICKS: u64 = 20;

/// Held battles and their members. Never saved: a restored world folds its
/// fights again from the attack orders it restores.
#[derive(Debug, Default)]
pub(crate) struct Held {
    battles: BTreeMap<u64, Battle>,
    /// Each held unit's battle.
    members: IdMap<u64>,
    /// The battle fought at each place (`PLACE_TILES` square).
    places: BTreeMap<(i32, i32), u64>,
    next: u64,
    /// Battles folded and dissolved since the world began; diagnostics only.
    pub(crate) folded: u64,
    pub(crate) dissolved: u64,
    /// Blows dealt by held battles since the world began; diagnostics only.
    pub(crate) blows: u64,
    /// Bodies hurt by the splash of held blows since the world began;
    /// diagnostics only (`counters.held_splash_victims`).
    pub(crate) splash_victims: u64,
    /// Fighters that found no ground beside an enemy, once a round;
    /// diagnostics only (`counters.held_waits`).
    pub(crate) waits: u64,
    /// Groups held through `hold_group_clash`; diagnostics only.
    pub(crate) group_clashes: u64,
    /// Refused groups' clash searches that ran; diagnostics only.
    pub(crate) clash_searches: u64,
    /// Groups whose clash search found nothing, with what it read.
    no_clash: IdMap<clash::NoClash>,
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
    /// Tick modulo the battle period. Restoring should preserve the first volley.
    phase: u64,
    members: BTreeMap<EntityId, Member>,
    /// The tiles of its members, for the watch test.
    bounds: TileRect,
    /// The places it holds in `Held::places`.
    places: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, Debug)]
struct Member {
    /// The tick from which its weapon time banks: when it would have walked
    /// into reach of its target. `u64::MAX` while it has none: no clock.
    from: u64,
    /// Ticks of weapon time banked toward its next blow.
    charge: u64,
    /// On the map he stays where he entered the battle. A loaded game
    /// measures it afresh.
    way: Way,
}

/// The ticks over which the fighters of a battle that ends look for a new
/// place to fight from.
const RELEASE_TICKS: u64 = 6;

impl GameWorld {
    /// The held-battle step of the combat phase: dissolve what became
    /// watched, fold new unwatched engagements, resolve the rounds due.
    pub(crate) fn advance_held_battles(&mut self, changed: &mut Vec<EntityId>) {
        let _span = self.part_span("combat_held");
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
            self.hold_ground(battle);
            self.dissolve_battle(battle, changed);
        }
        // Only fighters not yet held with their target are tested, and the
        // test reads the world alone: it runs on every worker.
        let held = &self.combat.held.members;
        let open: Vec<_> = self.combat.attackers.par_filter_map(|id, a| {
            let mine = held.get(&id);
            (mine.is_none() || mine != held.get(&a.target)).then_some((id, a.target))
        });
        self.combat.stats.contact_checks += open.len() as u32;
        // A contact can trace a dozen terrain steps. Split even modest
        // fights among the workers, then fold only in attacker order.
        let close = crate::game_world::parallel::map_with_grain(&open, 32, |&(id, target)| {
            self.in_contact(id, target)
        });
        for ((id, target), met) in open.into_iter().zip(close) {
            if met {
                self.hold_clash(&[id], &[target]);
            }
        }
        self.resolve_due_rounds(changed);
    }

    /// Two hostile groups that meet where no person watches fight as one
    /// held battle (the entry point for unwatched armies, #1370). Idle or
    /// attack-moving soldiers of each side are given the nearest member of
    /// the other as their target; villagers and units under other orders are
    /// held as targets only; who cannot come to an enemy yet is left alone
    /// (`muster`). Returns false, changing nothing, when a member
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
        let (Some(a), Some(b)) = (self.spot(side[0]), self.spot(other[0])) else {
            return false;
        };
        if !self.is_enemy(a.player, b.player) {
            return false;
        }
        let Some(Muster {
            side,
            other,
            orders,
        }) = self.muster(side, other)
        else {
            return false;
        };
        // A column is placed once a turn: what its men have marched since
        // counts, and their orders end the march.
        let strides: BTreeMap<EntityId, (i64, i64)> = side
            .iter()
            .chain(&other)
            .filter_map(|&id| Some((id, self.unpaid_stride(id)?)))
            .collect();
        for (id, target, origin) in orders {
            self.begin_autonomous_attack(id, target, origin);
        }
        let fighting = |id: &EntityId| {
            self.combat
                .attackers
                .get(id)
                .is_some_and(|a| side.contains(&a.target) || other.contains(&a.target))
        };
        if !side.iter().chain(&other).any(fighting) {
            return false;
        }
        // A clash joins the battles of its members and the battle already
        // fought at its place, so a melee of many duels is one battle.
        let places: Vec<_> = side
            .iter()
            .chain(&other)
            .filter_map(|&id| self.spot(id).map(|m| place(m.at)))
            .collect();
        let mut battles: Vec<u64> = side
            .iter()
            .chain(&other)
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
                let at = self.spot(side[0]).map_or(TileCoord::new(0, 0), |m| m.at);
                let held = &mut self.combat.held;
                held.next += 1;
                held.folded += 1;
                let id = held.next;
                held.battles.insert(
                    id,
                    Battle {
                        phase: {
                            let period = self.config.ticks(ROUND_TICKS);
                            (period - id % period) % period
                        },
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
        let joining = side.iter().chain(&other).copied();
        let joining: Vec<_> = joining.filter(|&id| !self.combat.held.holds(id)).collect();
        for &id in &joining {
            self.join_battle(battle, id, &strides);
        }
        // Whoever strikes a man busy with another may have measured his way
        // before that man had his own.
        let target = |id: &EntityId| self.combat.attackers.get(id).map(|a| a.target);
        let again: Vec<_> = joining
            .iter()
            .filter_map(|id| Some((id, target(id)?, *self.lookup.get(id)?)))
            .filter(|&(&id, enemy, _)| target(&enemy).is_some_and(|other| other != id))
            .map(|(&id, enemy, index)| (id, self.walk_in(index, enemy, &strides).0))
            .collect();
        if let Some(entry) = self.combat.held.battles.get_mut(&battle) {
            entry.members.extend(again);
        }
        true
    }

    /// Current battle membership, for camera diagnostics. A file is
    /// counted separately from a deployed, individually played soldier.
    pub fn battle_detail(&self, unit: &crate::GameUnit) -> (Option<u64>, bool) {
        let held = self.combat.held.members.get(&unit.id).copied();
        let detailed =
            self.vision.human_seats.is_empty() || self.watched_tile(unit.position.tile_floor());
        (
            held,
            detailed && held.is_none() && self.file_size(unit.id) == 1,
        )
    }

    /// Held battles folded and groups held through `hold_group_clash` since
    /// the world began, for the game score.
    pub fn held_battle_totals(&self) -> (u64, u64) {
        (self.combat.held.folded, self.combat.held.group_clashes)
    }

    /// Bodies hurt by the splash of held blows since the world began.
    pub fn held_splash_victims(&self) -> u64 {
        self.combat.held.splash_victims
    }

    /// Fighters of held battles that waited behind their comrades, once a
    /// round since the world began.
    pub fn held_waits(&self) -> u64 {
        self.combat.held.waits
    }

    /// The order an idle or attack-moving soldier would take in this clash.
    fn clash_target(&self, unit: &crate::GameUnit, enemies: &[EntityId]) -> Option<EntityId> {
        let ready = self.stands_idle(unit)
            || self.combat.resuming.contains_key(&unit.id)
            || self.offensive_continuation(unit.id).is_some();
        if !ready
            || unit.kind == crate::UnitKind::Villager
            || !held_weapon(unit.kind)
            || unit.stance == aoe_core::CombatStance::NoAttack
            || !self.armed(unit.player, unit.kind)
        {
            return None;
        }
        self.nearest_enemy(unit.player, unit.position, enemies, false)
    }

    /// Ticks between two blows of `unit`.
    fn strike_period(&self, unit: &crate::GameUnit) -> u64 {
        let stats = self.unit_state_stats(unit);
        u64::from(self.attack_period_ticks(stats.attack_period_centiseconds))
    }

    fn join_battle(&mut self, battle: u64, id: EntityId, strides: &BTreeMap<EntityId, (i64, i64)>) {
        let Some(&index) = self.lookup.get(&id) else {
            // A building is held as a target: it only takes blows.
            if let Some(footprint) = self.building(id).map(|b| b.footprint) {
                let held = &mut self.combat.held;
                held.members.insert(id, battle);
                if let Some(entry) = held.battles.get_mut(&battle) {
                    entry.bounds = union(entry.bounds, footprint);
                    let member = Member {
                        from: u64::MAX,
                        charge: 0,
                        way: Way::none(Goal::Building(footprint).centre()),
                    };
                    entry.members.insert(id, member);
                }
            }
            return;
        };
        let unit = self.units[index].state;
        let mut member = Member {
            from: u64::MAX,
            charge: 0,
            way: Way::none(unit.position),
        };
        if let Some(attacker) = self.combat.attackers.get(&id).copied() {
            if self.units[index].order.is_some() || unit.moving || unit.planning {
                self.stop_movement(index);
            }
            let (joins, far) = self.walk_in(index, attacker.target, strides);
            member = joins;
            self.route_metrics.held_approaches += u64::from(far);
        }
        let held = &mut self.combat.held;
        held.members.insert(id, battle);
        if let Some(entry) = held.battles.get_mut(&battle) {
            let tile = unit.position.tile_floor();
            entry.bounds = union(entry.bounds, TileRect::from_xywh(tile.x, tile.y, 1, 1));
            entry.members.insert(id, member);
        }
    }

    /// When and where a fighter who joins a battle is beside `target`, and
    /// whether that is more than a step away.
    fn walk_in(
        &self,
        index: usize,
        target: EntityId,
        strides: &BTreeMap<EntityId, (i64, i64)>,
    ) -> (Member, bool) {
        let unit = self.units[index].state;
        let stats = self.unit_state_stats(&unit);
        let (_, range) = self.native_attack_ranges(unit.player, &stats);
        let goal = self.attack_goal(target, unit.player);
        let goal = goal.map(|goal| self.met(unit.id, target, goal));
        let distance = goal.map_or(0, |goal| goal.distance_squared(unit.position).isqrt());
        let (mine, theirs) = self.marched_closer(&unit, target, strides);
        // Where a held man is counts what he has marched.
        let theirs = if self.combat.held.holds(target) {
            0
        } else {
            theirs
        };
        let left = (distance - mine - theirs).max(0);
        let from = self.tick.0 + self.closing_ticks(&unit, target, left, range);
        let own = mine + self.own_way(&unit, target, left, range);
        let ready = self.weapon_ready_tick(index);
        let member = Member {
            from,
            charge: self
                .strike_period(&unit)
                .saturating_sub(ready.saturating_sub(from)),
            way: Way {
                out: unit.position,
                stands: goal.map_or(unit.position, |goal| {
                    members::towards(unit.position, goal.centre(), own)
                }),
            },
        };
        let step = i64::from(CONTACT_TILES * aoe_core::FIXED_SUBUNITS_PER_TILE);
        (member, distance > range + step)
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
            let period = self.strike_period(&unit);
            self.set_weapon_cooldown(index, period.saturating_sub(member.charge));
        }
        self.stand_where_come(index, &member, now);
        if let Some(attacker) = self.combat.attackers.get_mut(&id) {
            // A battle that opens in view releases hundreds at once. They
            // strike what they reach now and look for a better place within
            // half a second, not all on this tick.
            let phase = (u64::from(id.0.wrapping_mul(2654435761)) * RELEASE_TICKS) >> 32;
            attacker.repath_tick = now + phase;
        }
        self.combat.quiet.leave_patrol(id);
        self.combat.quiet.wake(id);
        changed.push(id);
    }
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

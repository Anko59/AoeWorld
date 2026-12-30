//! Position searches for the attacker phase, computed side by side.
//!
//! The searches of one tick are the largest cost of the phase. They only
//! read the world, so those that the attacker loop is about to ask for are
//! computed first, in parallel, on the state at the start of the loop. The
//! loop then consumes them in canonical attacker order, so the outcome never
//! depends on the worker count.
use super::{FAR_REUSE_TILES, SPARE_SPOTS};
use crate::GameWorld;
use crate::game_world::combat::{
    Attacker,
    tick::{AttackRead, Goal},
};
use crate::game_world::route_scheduler::RegionAnswers;
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};

/// A smaller fight spends more on looking for searches to prefetch than the
/// few it has would save, so it runs inline.
const MIN_ATTACKERS: usize = 256;

/// Fewer predicted searches than this run inline: a fork-join and a second
/// look at each attacker would cost more than the searches save.
const MIN_PREFETCH: usize = 4;

/// An opening this near the straight way may shorten a detour: the local
/// search reads about 18 tiles round the attacker on open ground.
const OPENING_REACH: i32 = 32;

impl GameWorld {
    /// Ground closed, or the attackers have all acted.
    pub(crate) fn discard_attack_plans(&mut self) {
        if !self.combat.prefetched.is_empty() {
            self.combat.prefetched.clear();
        }
        self.combat.planned_routes.clear();
        self.combat.planned_issue = None;
        self.combat.reopened.clear();
    }

    /// An earlier blow opened `area` since the workers looked. A free place
    /// found by a short way is still there and the way to it still open, so
    /// only attackers near the opening that met closed ground, or found every
    /// place round their enemy taken, search again, and `search_reopened`
    /// lets them do it together. Dropping every plan in the world left all
    /// later attackers to search one after another whenever a building fell
    /// anywhere (#2436).
    pub(crate) fn reopen_attack_plans(&mut self, area: TileRect) {
        if self.combat.prefetched.is_empty() && self.combat.planned_routes.is_empty() {
            return;
        }
        let mut kept = std::mem::take(&mut self.combat.prefetched);
        let mut reopened = std::mem::take(&mut self.combat.reopened);
        kept.retain(|&id, (goal, search)| {
            let stale = !search.outlives_opening()
                && self.unit(id).is_none_or(|unit| {
                    let from = unit.position.tile_floor();
                    near_the_way(from, goal.centre().tile_floor(), area)
                });
            if stale {
                reopened.push(id);
            }
            !stale
        });
        self.combat.prefetched = kept;
        self.combat.reopened = reopened;
        self.combat
            .planned_routes
            .retain(|_, (_, plan)| plan.survives_opening(area));
    }

    /// The searches `reopen_attack_plans` dropped, again side by side. The
    /// fight is a large one already, so also when only a few were dropped.
    pub(in crate::game_world::combat) fn search_reopened(&mut self) {
        if !self.combat.reopened.is_empty() {
            let ids = std::mem::take(&mut self.combat.reopened);
            self.prefetch_attack_searches(&ids);
        }
    }

    pub(in crate::game_world::combat) fn prefetch_fight(&self, count: usize) -> bool {
        count >= MIN_ATTACKERS
    }

    /// A building fell during application. Read the affected orders again.
    fn prefetch_attack_searches(&mut self, fighters: &[EntityId]) {
        let goals = crate::game_world::parallel::map_with_grain(fighters, 32, |&id| {
            let attacker = self.combat.attackers.get(&id)?;
            let read = self.read_attack(id, attacker)?;
            Some((id, self.search_goal(&read, attacker)?))
        });
        self.prepare_searches(goals.into_iter().flatten());
    }

    pub(in crate::game_world::combat) fn prepare_searches(
        &mut self,
        goals: impl Iterator<Item = (EntityId, Goal)>,
    ) {
        let mut picked = goals.map(|(id, goal)| (id, goal, None)).collect::<Vec<_>>();
        if picked.get(MIN_PREFETCH - 1).is_none() {
            return;
        }
        let world = &*self;
        // A fixed split preserves task order and diagnostics at every
        // worker count. Like the check for a large fight, look for a full
        // group before batching. Every selected search runs in either case.
        let width = if picked.get(MIN_ATTACKERS - 1).is_some() {
            6
        } else {
            1
        };
        let closed = world.closed_approaches(&picked);
        // The region graph is fixed throughout this pass, even when
        // nobody shares a target or the approach is open.
        self.combat.region_answers = Some(RegionAnswers::for_searches(picked.len()));
        let world = &*self;
        let mut chunks = picked.chunks_mut(width).collect::<Vec<_>>();
        crate::game_world::parallel::par_each_mut(&mut chunks, |chunk| {
            let mut batch = (width > 1).then(super::batch::Blocked::default);
            for (id, goal, result) in chunk.iter_mut() {
                let mut crowd = None;
                if let Ok(mut search) = world.search_with_proof(
                    *id,
                    goal,
                    &mut crowd,
                    batch.as_mut(),
                    closed.contains(id),
                ) {
                    if search.free_spot
                        && let Some(taken) = search.destination
                    {
                        search.spares = world.spare_spots(*id, goal, taken);
                    }
                    let route = search
                        .destination
                        .filter(|_| !search.may_need_breach())
                        .and_then(|at| {
                            let unit = world.units.get(*world.lookup.get(id)?)?;
                            crate::game_world::combat::tick::stale_approach(
                                unit.order,
                                at,
                                unit.state.position.tile_floor(),
                            )
                            .then(|| Some((at, Box::new(world.plan_issue(*id, at)?))))?
                        });
                    *result = Some((search, crowd, route));
                }
            }
        });
        self.combat.region_answers = None;
        for (id, goal, result) in picked {
            if let Some((search, crowd, route)) = result {
                if let Some(route) = route {
                    self.combat.planned_routes.insert(id, route);
                }
                if let Some(crowd) = crowd {
                    self.combat.crowds.insert(id, crowd);
                }
                self.combat.prefetched.insert(id, (goal, search));
            }
        }
    }

    /// The goal of the position search `approach` would start for this
    /// attacker now, or `None` when it would not search. It mirrors the
    /// conditions of `approach`; a wrong guess only costs an unused result.
    pub(in crate::game_world::combat) fn search_goal(
        &self,
        read: &AttackRead,
        attacker: &Attacker,
    ) -> Option<Goal> {
        let index = read.index;
        let unit = self.units[index].state;
        if unit.hp == 0 || self.tick.0 < attacker.repath_tick || self.waiting_for_route(index) {
            return None;
        }
        let goal = read.goal?;
        let (_, range) = read.ranges();
        let distance = goal.distance_squared(unit.position);
        // In reach, it searches only while it drifts to a free melee slot;
        // those searches were half the serial ones of a large melee.
        if distance <= range * range && !self.approaching_melee_slot(index) {
            return None;
        }
        let order = self.units[index].order;
        if order.is_none() && self.units[index].last_movement_error.is_some() {
            return None;
        }
        let centre = goal.centre().tile_floor();
        let from = unit.position.tile_floor();
        let away = i64::from((from.x - centre.x).abs().max((from.y - centre.y).abs()));
        let far = attacker.far.is_some() || away > FAR_REUSE_TILES;
        if attacker.far.is_some_and(|f| f.centre == centre) && away > FAR_REUSE_TILES {
            return None;
        }
        if let Some(o) = order
            && !far
            && self.retains_attack_destination(unit, *attacker, goal, o.destination)
        {
            return None;
        }
        self.sealed_answer(unit.id, &goal).is_none().then_some(goal)
    }

    /// Up to `SPARE_SPOTS` free melee spots after `taken` that the unit
    /// reaches in a straight line, nearest first.
    fn spare_spots(
        &self,
        id: EntityId,
        goal: &Goal,
        taken: WorldPosition,
    ) -> [Option<WorldPosition>; SPARE_SPOTS] {
        let mut spares = [None; SPARE_SPOTS];
        let Some(unit) = self.unit(id) else {
            return spares;
        };
        // The melee ring is a poor fallback for a shot and can be
        // inside minimum range. Recompute the normal firing search only
        // if this shooter's chosen destination is actually taken.
        if !self.melee_attack_positions(&unit) {
            return spares;
        }
        let range = self
            .native_attack_ranges(unit.player, &self.unit_state_stats(&unit))
            .1;
        let mut found = self
            .melee_positions(&unit, range, goal)
            .filter(|&at| at != taken && self.contact_unclaimed(id, at))
            .filter(|&at| self.interaction_line_clear(unit.kind, unit.position, at));
        for slot in &mut spares {
            *slot = found.next();
            if slot.is_none() {
                break;
            }
        }
        spares
    }
}

fn near_the_way(from: TileCoord, to: TileCoord, area: TileRect) -> bool {
    let meets = |a: i32, b: i32, min: i32, max: i32| {
        a.min(b).saturating_sub(OPENING_REACH) < max
            && min <= a.max(b).saturating_add(OPENING_REACH)
    };
    meets(from.x, to.x, area.min.x, area.max.x) && meets(from.y, to.y, area.min.y, area.max.y)
}

#[cfg(test)]
mod tests;

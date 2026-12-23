//! What a worker prepares for a mover whose step is blocked: its sidestep, the
//! way round it will ask for, or a whole tick of waiting where it stands.
use super::super::refinement::Detour;
use super::super::{FastStep, Scratch, settling::GIVE_UP_AFTER_TICKS};
use super::sidestep::{Refused, Sidestep};
use super::*;
use crate::PlayerEconomy;
use aoe_core::EntityId;

/// The proposal of a blocked mover.
#[derive(Clone, Debug)]
pub(crate) struct Blocked {
    sidestep: Sidestep,
    detour: Option<Detour>,
    /// Nothing to try this tick: the step's `state` and `order` are those of a
    /// body that waits where it is.
    waits: bool,
}

impl Blocked {
    pub(in crate::game_world::movement_step) fn stepping(sidestep: Sidestep) -> Self {
        Self {
            sidestep,
            detour: None,
            waits: false,
        }
    }

    pub(in crate::game_world::movement_step) fn sidestep(&self) -> Sidestep {
        self.sidestep
    }
}

/// Answers valid only while one mover owns the ordered turn: no other body
/// moves then.
#[derive(Debug, Default)]
pub(crate) struct MoverTurn {
    pub(crate) work_approach: Option<(EntityId, WorldPosition, bool)>,
    pub(crate) melee_traffic: Option<(EntityId, WorldPosition, bool)>,
    /// What a worker prepared for it.
    pub(super) blocked: Option<Blocked>,
}

impl MoverTurn {
    /// Hands back the step to apply. Of a blocked lone mover only what a worker
    /// prepared is kept; a group member's step holds its own.
    pub(crate) fn begin(&mut self, mut step: FastStep) -> Option<FastStep> {
        if step.member.is_none() && step.blocked.is_some() {
            self.blocked = step.blocked.take();
            return None;
        }
        Some(step)
    }

    /// Whether the mover is blocked and has nowhere to step aside.
    pub(crate) fn stays(&self) -> bool {
        self.blocked
            .as_ref()
            .is_some_and(|blocked| blocked.sidestep.stays())
    }

    pub(in crate::game_world::movement_step) fn detour(&mut self) -> Option<&mut Detour> {
        self.blocked.as_mut()?.detour.as_mut()
    }
}

impl GameWorld {
    /// The proposal of a lone mover whose step to `proposed` was `refused`.
    /// `order` has this tick's distance taken off, `carry` is what is left.
    pub(in crate::game_world::movement_step) fn propose_blocked(
        &self,
        index: usize,
        (mut order, carry): (MovementOrder, u64),
        proposed: WorldPosition,
        refused: Refused,
        economy: Option<PlayerEconomy>,
    ) -> FastStep {
        let sidestep = self.plan_sidestep(index, proposed, self.sidestep_due(index), refused);
        let mut step = self.standing_step(index, Blocked::stepping(sidestep));
        if let Some(blocked) = &mut step.blocked {
            order.speed_carry = carry;
            if let Some((state, order)) = self.plan_wait(index, order, &sidestep, economy) {
                (step.state, step.order, step.keeps_moving) = (state, Some(order), true);
                blocked.waits = true;
            } else if let Some(order) = &self.units[index].order {
                blocked.detour = self.plan_detour(index, order);
            }
        }
        step
    }

    /// What a soldier or ship of war whose way is blocked becomes when the
    /// ordered pass would try nothing this tick. `None` whenever anything else
    /// may happen to it.
    fn plan_wait(
        &self,
        index: usize,
        mut order: MovementOrder,
        plan: &Sidestep,
        economy: Option<PlayerEconomy>,
    ) -> Option<(crate::GameUnit, MovementOrder)> {
        let stored = &self.units[index];
        let mut unit = stored.state;
        let (dx, dy) = delta(order.waypoint, unit.position);
        if stored.formation.is_some()
            || !plan.stays()
            || !(plan.names_a_body() || plan.walled())
            || matches!(
                unit.kind,
                crate::UnitKind::Villager | crate::UnitKind::FishingShip
            )
            || self.has_work_task(unit.id)
            || self.may_try_a_way_round(index, &order)
            || self.obstruction_turns(index)
            || self.stranded_off_ground(index)
            || (order.waypoint != order.destination
                && dx * dx + dy * dy <= 1536 * 1536
                && self.local_position_occupied(index, order.waypoint))
        {
            return None;
        }
        order.origin = unit.position;
        order.segment_length = crate::game_path::segment_length(dx, dy);
        order.travelled = 0;
        unit.previous_position = unit.position;
        unit.moving = true;
        unit.planning = false;
        if self.hunting_target(unit.id).is_none() && !self.combat.attackers.contains_key(&unit.id) {
            unit.task = UnitTask::Moving;
        }
        (!self.unit_vision_stale(&unit, economy)).then_some((unit, order))
    }

    /// Whether the ordered pass may search for a way round a blocked body on
    /// this tick, ask for another route or end its order.
    fn may_try_a_way_round(&self, index: usize, order: &MovementOrder) -> bool {
        let stored = &self.units[index];
        let unit = &stored.state;
        let blocked = stored.obstruction.map_or(0, |o| o.blocked);
        let searched = stored.obstruction.map_or(u64::MAX, |o| o.search_tick);
        let retry = self.local_retry(unit.id);
        let searches = if searched == u64::MAX {
            retry || blocked + self.config.reference_ticks_per_tick() >= 8
        } else {
            self.tick.0.saturating_sub(searched) >= 8
        };
        let waypoint = order.waypoint.tile_floor();
        let walled_in = retry
            && (self.economy.blocked_tiles.contains(&waypoint)
                || !self
                    .unit_tile_passable(unit.kind, waypoint, &|| false)
                    .unwrap_or(false));
        let settles = blocked >= 16
            && self.can_adjust_arrival(index)
            && stored.obstruction.is_some_and(|obstruction| {
                let (dx, dy) = delta(unit.position, obstruction.goal);
                dx * dx + dy * dy <= 768 * 768
            });
        searches || walled_in || settles || blocked >= GIVE_UP_AFTER_TICKS
    }

    /// Whether the mover at `turn` spends the tick waiting, as a worker planned:
    /// the body in its way has not moved. Otherwise the ordered path takes it
    /// and its sidestep is still of use.
    pub(crate) fn waits_out(
        &mut self,
        scratch: &mut Scratch,
        turn: usize,
        still_moving: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let Some(proposal) = scratch.proposal(turn) else {
            return false;
        };
        let Some((index, state, order, plan)) = proposal.as_ref().and_then(|step| {
            let blocked = step.blocked.as_ref().filter(|blocked| blocked.waits)?;
            Some((step.index, step.state, step.order?, blocked.sidestep))
        }) else {
            return false;
        };
        let stands = self.units.get(index).is_some_and(|stored| {
            stored.state.id == state.id
                && stored.state.hp == state.hp
                && stored.state.attack_target == state.attack_target
                && stored.state.position == plan.from()
                && stored.formation.is_none()
                && stored.order.is_some_and(|now| {
                    (now.destination, now.waypoint) == (order.destination, order.waypoint)
                })
        });
        if !stands || !(plan.walled() || self.still_in_the_way(&plan)) {
            return false;
        }
        *proposal = None;
        self.record_unit_obstruction(index);
        self.remember_blocker(index, &plan);
        let differs = self.units[index].state != state;
        let stored = self.units.unreported(index);
        stored.state = state;
        stored.order = Some(order);
        if differs {
            self.units.report(state.id);
            changed.push(state.id);
        }
        still_moving.push(state.id);
        self.observe_unit_progress(index);
        true
    }
}

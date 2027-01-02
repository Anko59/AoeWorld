//! A player's army waypoints belong to the command roster. Individual companies
//! can pause to fight or finish at different times without consuming the FIFO.
use super::*;
use crate::{EconomyError, GameWorldError, MovementWaypoint};

/// Turns of one march on which a mind may do something else than carry it out. After them
/// today's march carries it to its end, so no mind can hold the player's order open.
const STRAY_TURNS: u8 = 60;

impl GameWorld {
    /// In a contest no march of today helps a mind that never carries out its own: called every
    /// second, this gives back the turns a mind may stray.
    #[cfg(feature = "bench-fixtures")]
    pub fn stage_unaided_march(&mut self, captain: EntityId) {
        if let Some(army) = self.economy.captains.armies.get_mut(&captain) {
            army.strayed = 0;
        }
    }

    pub(in crate::game_world::economy) fn issue_owner_captain_move(
        &mut self,
        id: EntityId,
        destination: WorldPosition,
        queued: bool,
    ) -> Result<(), EconomyError> {
        let attack_move = true;
        // A successor can be steered around danger. His waypoints belong to
        // him alone until he reaches his company, even across a save.
        if self.awaiting_captain(id) {
            let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
            return self.issue_formation_move(
                unit.player,
                &[id],
                aoe_core::Formation::Line,
                destination,
                queued,
                attack_move,
            );
        }
        let destination = if self.config.valid_map_position(destination) {
            let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
            self.muster_destination(
                unit.player,
                &[id],
                unit.position,
                self.config.snap_ground_position(destination),
            )?
        } else {
            destination
        };
        let destination = self.validate_queued_leg(id, destination, attack_move)?;
        let army = self
            .economy
            .captains
            .armies
            .get_mut(&id)
            .ok_or(EconomyError::UnknownEntity)?;
        if queued && army.owner_march.is_some() {
            if army.waypoints.len() + 1 >= Self::move_queue_width() {
                return Err(EconomyError::OrderTooLarge);
            }
            army.waypoints.push_back((destination, attack_move));
            return Ok(());
        }
        self.start_owner_captain_move(id, destination)?;
        self.economy
            .captains
            .armies
            .get_mut(&id)
            .ok_or(EconomyError::UnknownEntity)?
            .waypoints
            .clear();
        Ok(())
    }

    pub(super) fn start_owner_captain_move(
        &mut self,
        id: EntityId,
        destination: WorldPosition,
    ) -> Result<(), EconomyError> {
        let attack_move = true;
        let prior = &self.economy.captains.armies[&id];
        let changed =
            prior.destination != Some(destination) || prior.owner_march != Some(attack_move);
        if changed {
            let commander = self.unit(id).ok_or(GameWorldError::UnknownEntity)?;
            self.issue_formation_move(
                commander.player,
                &[id],
                aoe_core::Formation::Line,
                destination,
                false,
                true,
            )?;
            self.cancel_transport_journey(id);
            self.move_queues.remove(&id);
            let army = self
                .economy
                .captains
                .armies
                .get_mut(&id)
                .ok_or(GameWorldError::UnknownEntity)?;
            army.destination = Some(destination);
            army.routed = None;
            army.layout = None;
            army.commander_march = None;
            army.follow = None;
            army.forget_standing_orders();
            for company in &mut army.companies {
                company.march = None;
                company.final_leg = false;
            }
        }
        let army = self
            .economy
            .captains
            .armies
            .get_mut(&id)
            .ok_or(GameWorldError::UnknownEntity)?;
        army.owner_march = Some(attack_move);
        if changed {
            army.crossing = None;
            army.crossing_after = 0;
        }
        army.solo = false;
        army.state = CaptainState::Marching;
        self.cancel_captain_recall(id);
        self.set_army_intent(
            id,
            Some(crate::ArmyGoal::March {
                destination,
                attack_move,
            }),
        );
        Ok(())
    }

    pub(crate) fn owner_captain_waypoints(&self, id: EntityId) -> Option<Vec<MovementWaypoint>> {
        let army = self.economy.captains.armies.get(&id)?;
        let at = army.destination?;
        let attack_move = army.owner_march?;
        Some(
            std::iter::once((at, attack_move))
                .chain(army.waypoints.iter().copied())
                .map(|(at, attack_move)| MovementWaypoint::individual(at, attack_move))
                .collect(),
        )
    }

    pub(super) fn advance_owner_captain_move(
        &mut self,
        captain: GameUnit,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let id = captain.id;
        let army = &self.economy.captains.armies[&id];
        let Some(goal) = army.destination else { return };
        // Survey before asking the formation planner for a frontier. On a
        // winding river that frontier can be a long march along the shore,
        // beyond the bridge the Engineers could have laid directly ahead.
        let leg = army
            .routed
            .unwrap_or_else(|| self.march_bank(captain, goal).unwrap_or(goal));
        let army = &self.economy.captains.armies[&id];
        let available = self.live_army(captain);
        let reached_or_failed = |id| {
            self.unit(id).is_none_or(|u| u.hp == 0 || self.embarked(id))
                || self.movement_failure(id).is_some()
        };
        // A routed formation can still have its commander away on a
        // separate order. Finishing that detour does not finish this leg.
        let finished = (army.routed == Some(leg) || reached_or_failed(id))
            && army
                .order
                .is_none_or(|(to, _)| to == self.config.snap_ground_position(leg))
            && army.companies.iter().all(|s| {
                (s.final_leg && s.march.is_some_and(|(objective, _)| objective == leg))
                    || s.members.iter().copied().all(reached_or_failed)
            })
            && available.iter().all(|u| !self.captain_unit_busy(u));
        if !finished {
            self.command_march(captain, leg, changed, work);
            return;
        }
        if self.bridge_the_way(captain, goal, changed, work) {
            return;
        }
        let Some(army) = self.economy.captains.armies.get_mut(&id) else {
            return;
        };
        let mut waypoints = std::mem::take(&mut army.waypoints);
        while let Some((destination, _)) = waypoints.pop_front() {
            if self.start_owner_captain_move(id, destination).is_ok() {
                if let Some(army) = self.economy.captains.armies.get_mut(&id) {
                    army.waypoints = waypoints;
                }
                return;
            }
        }
        if let Some(army) = self.economy.captains.armies.get_mut(&id) {
            army.owner_march = None;
            army.destination = None;
            army.state = CaptainState::Idle;
        }
        self.set_army_intent(id, None);
    }

    /// Ask the mind how to get on with the player's march.
    fn command_march(
        &mut self,
        captain: GameUnit,
        leg: WorldPosition,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let id = captain.id;
        let strayed = self.economy.captains.armies[&id].strayed;
        let mind = self
            .captain_mind(captain.player)
            .filter(|_| strayed < STRAY_TURNS);
        let looks = mind.as_ref().is_some_and(|m| m.watches_march());
        let survey = looks.then(|| self.captain_survey(id)).flatten();
        if let Some((_, visits)) = &survey {
            if let Some(army) = self.economy.captains.armies.get_mut(&id) {
                army.scan = visits.next;
            }
            work.unit_visits += visits.units;
            work.building_visits += visits.tiles;
        }
        let seen = survey.as_ref().map(|(seen, _)| seen);
        let Some(view) = self.captain_view(captain, seen, Some(leg)) else {
            return;
        };
        let plan = mind::command(&mind, &view);
        let marches = plan.march.is_some_and(|march| march.to == leg);
        // Whether the whole plan serves the march: as one army, or company by company.
        let carries = plan.orders.iter().all(|o| o.to == leg)
            && (marches
                || plan.march.is_none()
                    && !plan.orders.is_empty()
                    && view.companies.iter().all(|c| {
                        let who = mind::CaptainActor::Company(c.leader);
                        plan.orders.iter().any(|o| o.who == who)
                    }));
        let one_by_one = plan.march.is_none();
        let Some(army) = self.economy.captains.armies.get_mut(&id) else {
            return;
        };
        let routed = army.routed;
        // Back from a detour: it is not the march, however close to it, so order afresh.
        if strayed > 0 && marches && army.commander_march.is_some_and(|(to, _)| to != leg) {
            army.commander_march = None;
        }
        // Company-only orders leave the commander's own detour intact.
        // They cannot renew that detour indefinitely.
        let aside = one_by_one
            && army
                .order
                .is_some_and(|(to, _)| to != self.config.snap_ground_position(leg))
            && !plan
                .orders
                .iter()
                .any(|o| o.who == mind::CaptainActor::Captain);
        if !carries || aside {
            army.strayed = strayed.saturating_add(1);
        }
        self.apply_captain_plan(captain, plan, changed, work);
        // A company with nobody to order is not in the view. It must not hold up the march.
        if one_by_one {
            self.pass_over_held_companies(id, leg);
        }
        let Some(army) = self.economy.captains.armies.get_mut(&id) else {
            return;
        };
        // `routed` is the player's leg. Only the army's march to it may move it.
        if !marches {
            army.routed = routed;
        }
        // A lone Captain ordered there is as good as the march, and so are companies
        // sent to the leg one by one.
        let all_sent = if army.companies.is_empty() {
            !marches && carries
        } else {
            army.companies
                .iter()
                .all(|c| c.final_leg && c.march.is_some_and(|(to, _)| to == leg))
        };
        if all_sent {
            army.routed = Some(leg);
        }
    }

    /// Only members of a due office are considered, in roster order.
    pub(super) fn return_to_company(&mut self, id: EntityId) {
        if self.economy.captains.manual.is_empty() {
            return;
        }
        let Some(army) = self.economy.captains.armies.get(&id) else {
            return;
        };
        let ready: Vec<_> = army
            .members
            .iter()
            .copied()
            .filter(|m| {
                self.economy.captains.manual.contains_key(m)
                    && self.unit(*m).is_some_and(|u| {
                        !self.captain_unit_busy(&u)
                            && !u.auto_scout
                            && !self.embarked(*m)
                            && !self.combat.patrols.contains_key(m)
                            && !self.move_queues.contains_key(m)
                            && !self.economy.builders.contains_key(m)
                            && !self.economy.garrison_orders.contains_key(m)
                            && !self
                                .economy
                                .transport_journeys
                                .values()
                                .any(|j| j.passengers.contains(m))
                    })
            })
            .collect();
        if ready.is_empty() {
            return;
        }
        // A completed formation can still own the old slots. Release them
        // before the company decides who needs its existing march.
        self.leave_groups(&ready);
        for &member in &ready {
            self.economy.captains.manual.remove(&member);
            self.economy.captains.controlled.mark([member]);
            self.economy.captains.returns += 1;
        }
        let Some(army) = self.economy.captains.armies.get_mut(&id) else {
            return;
        };
        let mut regroup = Vec::new();
        for company in &mut army.companies {
            if company.members.iter().any(|m| ready.contains(m)) {
                company.final_leg = false;
                if army.destination.is_none() {
                    regroup.push(company.members.clone());
                }
            }
        }
        // With no next march, regroup on the first available company
        // member still in position, or on the Captain if all were away.
        let Some(captain) = self.unit(id) else {
            return;
        };
        if self.embarked(id) || self.navy_ferry_holds(id) {
            return;
        }
        for company in regroup {
            let group: Vec<_> = company
                .into_iter()
                .filter(|&m| {
                    self.captain_controller(m) == Some(id)
                        && !self.embarked(m)
                        && !self.economy.builders.contains_key(&m)
                        && self
                            .unit(m)
                            .is_some_and(|u| u.hp > 0 && !self.captain_unit_busy(&u))
                })
                .collect();
            if !group.is_empty() {
                let anchor = group
                    .iter()
                    .find(|m| !ready.contains(m))
                    .and_then(|&m| self.unit(m))
                    .map_or(captain.position, |u| u.position);
                let _ = self.issue_formation_move(
                    captain.player,
                    &group,
                    aoe_core::Formation::Line,
                    anchor,
                    false,
                    true,
                );
            }
        }
    }

    pub(in crate::game_world::economy) fn captain_unit_busy(&self, u: &GameUnit) -> bool {
        u.moving
            || u.planning
            || u.attack_target.is_some()
            || self.combat.resuming.contains_key(&u.id)
            || self.movement_goal(u.id).is_some()
    }

    pub(crate) fn captain_has_owner_order(&self, u: GameUnit) -> bool {
        let army = &self.economy.captains.armies[&u.id];
        self.awaiting_captain(u.id)
            || army.owner_march.is_some()
            || self.economy.garrison_orders.contains_key(&u.id)
            || (army.solo && self.captain_unit_busy(&u))
            || self.captain_has_explicit_attack(u.id)
    }

    pub(super) fn captain_has_explicit_attack(&self, id: EntityId) -> bool {
        self.combat
            .attackers
            .get(&id)
            .is_some_and(|attack| attack.origin.is_none() && attack.resume.is_none())
    }
}

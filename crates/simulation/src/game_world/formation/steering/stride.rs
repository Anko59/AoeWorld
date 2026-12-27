//! With a human seat, a mover no human client shows at unit zoom steps
//! on its stride and banks each skipped tick's movement in its carry. A
//! formation strides on its leader's phase. Peaceful AI ranks can follow
//! their anchor on a longer clock. A person's soldiers keep short steps
//! and engage at full rate, including outside the camera.
use super::*;
use crate::game_world::agenda::Phase;
mod ranks;

/// Reference ticks between two steps of an unseen mover (`WorldConfig::ticks`).
pub(crate) const STRIDE: u64 = 14;
/// Reference ticks between two steps of an unseen group whose leader waits
/// for its route or has finished it: it only settles into its slots around a
/// still anchor. On the owner's Anatolia 4 (99 AIs) about 70% of moving
/// groups wait, and half of the group steering was spent on them (#978); at
/// 250k units 87% of live groups had finished their route (#1189). Only the
/// waiting groups skip banking: their slots do not move at all.
pub(crate) const WAITING_STRIDE: u64 = 32;

/// What a group does this tick (`group_turn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// Off its turn, nothing seen or fighting: it sits out.
    SitsOut,
    /// Unseen and not fighting, it steers because it is its turn.
    Due,
    /// Keep a visible AI anchor on its route while the ranks bank their walk.
    Ranks(u64),
    /// A member is seen or fighting: it steers every tick.
    Steers,
}

impl GameWorld {
    /// Removes the movers that sit out this tick, or ride (`ride.rs`), and
    /// puts them to sleep until their next turn; riders moved go to `changed`.
    pub(crate) fn park_unseen_movers(
        &mut self,
        movers: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) {
        if self.vision.human_seats.is_empty() {
            return;
        }
        self.passes.record(
            crate::game_world::Pass::ChasedRebuild,
            self.combat.attackers.len(),
        );
        // Mark while reading. Splitting this pass only copied one id per
        // attacker into temporary lists for this same caller to mark.
        self.combat.chased.clear();
        for order in self.combat.attackers.values() {
            self.combat.chased.insert(order.target);
        }
        // Most movers simply step: workers name them, and only the others are
        // looked at in order.
        let world = &*self;
        let steps = crate::game_world::parallel::scan(movers, |&id| world.surely_steps(id));
        let mut steps = steps.into_iter();
        movers.retain(|&id| {
            if steps.next() == Some(true) {
                return true;
            }
            if !self.economy.commuting.is_empty() && self.advance_commute(id, changed) {
                return false;
            }
            // A probe row keeps unwatched riders still too.
            let rides = self.lookup.get(&id).copied().is_some_and(|index| {
                !self.unwatched_still_unit(index) && self.ride(index, changed)
            });
            if !rides && self.bank_field_approach(id) {
                return false;
            }
            let park = rides || self.park_unseen(id, false);
            if park {
                let wake = self.rides.wake_of(id);
                let wake = wake.unwrap_or_else(|| self.sit_out_until_turn(id));
                self.agenda.schedule(Phase::Mover, id, wake);
                if !rides
                    && self
                        .lookup
                        .get(&id)
                        .is_some_and(|&index| self.waiting_for_route(index))
                {
                    self.route_sleepers.insert(id);
                }
            }
            !park
        });
    }

    /// Whether nothing below lets `id` sit this tick out, on the picture
    /// before anybody rides.
    fn surely_steps(&self, id: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        !self.economy.commuting.contains_key(&id)
            && !self.unwatched_still_unit(index)
            && !self.rides.under_way(id)
            && !(self.units[index].order.is_some() && self.rides(index))
            && self.field_approach_turn(id).is_none()
            && !self.sits_out(index)
    }

    /// Distant combatants use the same path and movement credit. Put the
    /// final approach on the battle clock too, so no collision proposal or
    /// target search runs until the next step. A wake can interrupt it.
    fn bank_field_approach(&mut self, id: EntityId) -> bool {
        let Some((index, left)) = self.field_approach_turn(id) else {
            return false;
        };
        if !self.bank_rest(index, id, false, left) {
            return false;
        }
        self.agenda.schedule(Phase::Mover, id, self.tick.0 + left);
        self.route_metrics.field_steps += left;
        true
    }

    /// The ticks a fighter's far approach can be banked for now.
    fn field_approach_turn(&self, id: EntityId) -> Option<(usize, u64)> {
        let &index = self.lookup.get(&id)?;
        let actor = &self.units[index];
        let u = &actor.state;
        let enemy = u.attack_target?;
        if actor.formation.is_some()
            || actor.order.is_none()
            || actor.obstruction.is_some()
            || u.planning
            || u.kind.is_naval()
            || !self.holdable(id)
            || !self.holdable(enemy)
        {
            return None;
        }
        let stride = self.config.ticks(20).max(1);
        let phase = (self.tick.0 + u64::from(id.0)) % stride;
        if phase == 0 {
            return None;
        }
        let goal = self.attack_goal(enemy, u.player)?;
        let (_, range) = self.native_attack_ranges(u.player, &self.unit_state_stats(u));
        (goal.distance_squared(u.position) > (range + 512).pow(2))
            .then_some((index, stride - phase))
    }

    /// Attributes the movers that step this tick, after the parked ones left:
    /// carriers by whether their group rides, lone steps by who sees them,
    /// and the `visited` movers that parked. Diagnostics only.
    pub(crate) fn count_movers_stepped(&self, movers: &[EntityId], visited: usize) {
        use crate::game_world::Pass;
        // Carriers riding, carriers otherwise, lone seen, lone unseen.
        let mut kinds = [0usize; 4];
        for &id in movers {
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let slot = if self.units[index].formation == Some(id) {
                if self.formations.dozing_ride(&id) {
                    0
                } else {
                    1
                }
            } else if self.unseen_bystander(index) {
                3
            } else {
                2
            };
            kinds[slot] += 1;
        }
        self.passes
            .record(Pass::ParkVisits, visited.saturating_sub(movers.len()));
        let passes = [
            Pass::CarrierStepsRiding,
            Pass::CarrierStepsOther,
            Pass::LoneStepsSeen,
            Pass::LoneStepsUnseen,
        ];
        for (pass, count) in passes.into_iter().zip(kinds) {
            self.passes.record(pass, count);
        }
    }

    /// Movers the movement phase visited since the world began (#1524 W1:
    /// a unit nothing touches is not visited).
    pub fn movement_visits(&self) -> u64 {
        self.agenda.visited(Phase::Mover)
    }

    /// Movers whose sleep ends this tick rejoin the movers (`agenda`). A
    /// sleeper an order woke early moves now, and its wake is dropped.
    pub(crate) fn wake_due_movers(&mut self, movers: &mut Vec<EntityId>) {
        for &id in movers.iter() {
            self.agenda.cancel(Phase::Mover, id);
        }
        if self.agenda.drain(Phase::Mover, self.tick.0, movers) {
            movers.sort_unstable();
            movers.dedup();
        }
    }

    /// The tick of a sitting-out mover's next turn; the walk of the ticks
    /// before it, which it would sit out one by one, is banked now.
    fn sit_out_until_turn(&mut self, id: EntityId) -> u64 {
        let tick = self.tick.0;
        let Some(&index) = self.lookup.get(&id) else {
            return tick + 1;
        };
        let phase = self.units[index].formation.unwrap_or(id);
        let stride = self.config.ticks(self.stride_of(phase)).max(1);
        let left = stride - (tick + u64::from(phase.0)) % stride;
        if left > 1 {
            self.bank_rest(index, id, false, left - 1);
        }
        tick + left
    }

    /// On a human client's screen at unit zoom, or near it (`views.rs`).
    fn seen_by_a_person(&self, index: usize) -> bool {
        let unit = &self.units[index].state;
        self.watched_tile(unit.position.tile_floor()) && !self.embarked(unit.id)
    }

    /// Whether the unit at `index` sits out this tick: it is an unseen
    /// bystander and its turn (its leader's, in a formation) is not due.
    fn sits_out(&self, index: usize) -> bool {
        let id = self.units[index].state.id;
        let phase = self.units[index].formation.unwrap_or(id);
        !self.vision.human_seats.is_empty()
            && (self.unwatched_still_unit(index)
                || !(self.tick.0 + u64::from(phase.0))
                    .is_multiple_of(self.config.ticks(self.stride_of(phase))))
            && (self.unseen_bystander(index) || self.unseen_approach(index))
    }

    /// A lone fighter nobody sees, still well out of reach of its target,
    /// walks there in strides; only the last tiles are stepped.
    fn unseen_approach(&self, index: usize) -> bool {
        let u = &self.units[index].state;
        let Some(attacker) = self.combat.attackers.get(&u.id) else {
            return false;
        };
        if self.units[index].formation.is_some()
            || !(u.moving || u.planning)
            || self.vision.human_seats.contains(&u.player)
            || self.seen_by_a_person(index)
        {
            return false;
        }
        let Some(goal) = self.attack_goal(attacker.target, u.player) else {
            return false;
        };
        let (_, range) = self.native_attack_ranges(u.player, &self.unit_state_stats(u));
        let reach = range + 3 * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
        goal.distance_squared(u.position) > reach * reach
    }

    /// The stride of the unit or group led by `phase`: longer for a group
    /// whose leader waits for its route.
    pub(super) fn stride_of(&self, phase: EntityId) -> u64 {
        self.stride_period(
            self.lookup.get(&phase).copied(),
            self.formations.contains_key(&phase),
        )
    }

    /// Keep a person's troops on their tactical clock through a pan. A
    /// working villager needs short steps between a load and its drop-off.
    fn stride_period(&self, carrier: Option<usize>, grouped: bool) -> u64 {
        let Some(index) = carrier else { return STRIDE };
        let unit = &self.units[index].state;
        // A group without a route only settles around a still anchor.
        let waiting =
            grouped && (self.units[index].order.is_none() || self.waiting_for_route(index));
        if self.vision.human_seats.contains(&unit.player)
            || (unit.kind == crate::UnitKind::Villager && self.has_work_task(unit.id))
        {
            return if waiting { 16 } else { 4 };
        }
        if waiting { WAITING_STRIDE } else { STRIDE }
    }

    /// Whether the group led by `phase` waits for its leader's route.
    pub(super) fn waits_for_route(&self, phase: EntityId) -> bool {
        self.formations.contains_key(&phase)
            && self
                .lookup
                .get(&phase)
                .is_some_and(|&index| self.waiting_for_route(index))
    }

    /// No person sees the unit at `index` and it is not fighting, attacking
    /// or attacked. Fighters keep the full model: an attacker that moves in
    /// jumps strikes less often (the first stride experiment lost 5-7% of
    /// kills per tick), and so does one chasing a target that moves in jumps.
    pub(crate) fn unseen_bystander(&self, index: usize) -> bool {
        let id = self.units[index].state.id;
        !self.vision.human_seats.is_empty()
            && !self.combat.attackers.contains_key(&id)
            && self.units[index].state.attack_target.is_none()
            && !self.combat.chased.contains(id)
            && !self.seen_by_a_person(index)
    }

    /// Whether every steered member sits out this tick.
    #[cfg(test)]
    pub(super) fn group_sits_out(&self, leader: EntityId, group: &Group) -> bool {
        self.group_turn(leader, group) == Turn::SitsOut
    }

    /// What the group led by `leader` does this tick: it sits out when it is
    /// not its stride turn and no member is seen or fighting.
    fn group_turn(&self, leader: EntityId, group: &Group) -> Turn {
        if self.vision.human_seats.is_empty() {
            return Turn::Steers;
        }
        let carrier = self.lookup.get(&leader).copied();
        let stride = self.stride_period(carrier, true);
        let off_turn = carrier.is_some_and(|index| self.unwatched_still_unit(index))
            || !(self.tick.0 + u64::from(leader.0)).is_multiple_of(self.config.ticks(stride));
        let unseen = group.members.iter().filter(|m| !m.detached).all(|m| {
            // A member on this leader's phase passes its stride test with
            // the group: only its own sight is left to ask (the repeated
            // test was half of group preparation at 250k units, #978).
            self.lookup.get(&m.id).is_some_and(|&index| {
                if self.units[index].formation == Some(leader) {
                    self.unseen_bystander(index)
                } else {
                    self.sits_out(index)
                }
            })
        });
        match (unseen, off_turn) {
            (true, true) => Turn::SitsOut,
            (true, false) => Turn::Due,
            (false, _) => self
                .rank_turn(leader, group)
                .map_or(Turn::Steers, Turn::Ranks),
        }
    }

    /// True when `id` sits out this tick (see `sits_out`). Its skipped
    /// movement is banked: `as_member` when its group's steering parks it,
    /// else the movers' loop does (see `bank_rest`).
    pub(crate) fn park_unseen(&mut self, id: EntityId, as_member: bool) -> bool {
        if self.vision.human_seats.is_empty() {
            return false;
        }
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        self.sits_out(index) && self.bank_rest(index, id, as_member, 1)
    }

    /// Splits the unsettled active groups into those whose every steered
    /// member sits out and those that steer, in leader order, and names the
    /// steering groups that only steer because it is their turn. Each verdict
    /// only reads the world: decided on workers (a serial pass at 7 ms a
    /// tick, #978).
    pub(super) fn groups_that_sit_out(&mut self) -> (Vec<EntityId>, Vec<EntityId>) {
        let candidates = self
            .formations
            .active
            .iter()
            .filter(|(_, group)| !group.settled)
            .collect::<Vec<_>>();
        let verdicts =
            crate::game_world::parallel::par_map_each(&candidates, |&(&leader, group)| {
                self.group_turn(leader, group)
            });
        let (mut resting, mut steering, mut on_turn) = (Vec::new(), Vec::new(), Vec::new());
        let mut ranks = Vec::new();
        for (&(&leader, _), turn) in candidates.iter().zip(verdicts) {
            match turn {
                Turn::SitsOut => resting.push(leader),
                Turn::Ranks(wake) => ranks.push((leader, wake)),
                Turn::Due => {
                    on_turn.push(leader);
                    steering.push(leader);
                }
                Turn::Steers => steering.push(leader),
            }
        }
        for (leader, wake) in ranks {
            self.route_metrics.rank_turns += 1;
            self.doze_group(
                leader,
                wake,
                self.tick.0,
                !self.waits_for_route(leader),
                false,
            );
        }
        self.formations.on_turn = on_turn;
        (resting, steering)
    }

    /// Removes the group members that sit out this tick and banks their
    /// walk. Banking writes carries only, never what `sits_out` reads, so
    /// every verdict is decided on workers first. A member of a group on its
    /// turn (`Formations::on_turn`, in leader order) steps: it is on its
    /// leader's phase and was found unseen, so it is not asked again.
    pub(super) fn park_unseen_members(&mut self, movers: &mut Vec<EntityId>) {
        if self.vision.human_seats.is_empty() {
            return;
        }
        let on_turn = &self.formations.on_turn;
        let sits = crate::game_world::parallel::scan(movers, |id| {
            self.lookup.get(id).is_some_and(|&index| {
                self.units[index]
                    .formation
                    .is_none_or(|leader| on_turn.binary_search(&leader).is_err())
                    && self.sits_out(index)
            })
        });
        let mut sits = sits.into_iter();
        movers.retain(|&id| {
            !(sits.next() == Some(true) && self.bank_rest(self.lookup[&id], id, true, 1))
        });
    }

    /// Banks the slot walk the member `id` of `leader`'s group skips.
    fn bank_slot_walk(&mut self, index: usize, id: EntityId, leader: EntityId, ticks: u64) -> bool {
        let unit = self.units[index].state;
        let own = self.movement_speed(unit.kind, unit.player);
        let Some(group) = self.formations.get(&leader) else {
            return false;
        };
        let road = self.member_pace(group, &unit, own);
        let Some(group) = self.formations.get_mut(&leader) else {
            return false;
        };
        let Some(member) = group.member_index(id) else {
            return false;
        };
        let credit = super::super::matched_speed(group.pace, road);
        group.members[member].carry = group.members[member]
            .carry
            .saturating_add(credit.saturating_mul(ticks));
        true
    }

    /// Banks the movement the unit at `index` skips in `ticks` ticks: one
    /// call gives the credit of `ticks` calls of one.
    ///
    /// A leader carrying its group on its order sits in two lists: the
    /// movers' loop, where its order moves the anchor, and its group's
    /// steering, where it walks its own slot. Each banks its own part:
    /// `as_member` the slot walk, else the anchor. Banking the anchor in both
    /// moved a strided group 1.5 times as fast as its pace (parity test 3:
    /// first contact 12 s sooner, knights ahead of their archers); banking
    /// no slot walk left the leader trailing at a quarter pace (test 4).
    pub(crate) fn bank_rest(
        &mut self,
        index: usize,
        id: EntityId,
        as_member: bool,
        ticks: u64,
    ) -> bool {
        let unit = self.units[index].state;
        // A formation member has no order of its own: it banks the credit
        // `formation_motion` would give it this tick. So does a leader that
        // walks its own slot without an order.
        if let Some(leader) = self.units[index].formation
            && (leader != id || self.units[index].order.is_none() || as_member)
        {
            return self.bank_slot_walk(index, id, leader, ticks);
        }
        if self.units[index].order.is_none() {
            return false;
        }
        let banked = match self.formations.get(&id) {
            Some(group) => group.pace.0,
            None => {
                self.road_speed(
                    unit.kind,
                    unit.position,
                    self.movement_speed(unit.kind, unit.player),
                )
                .0
            }
        };
        self.units
            .bank_speed_carry(index, banked.saturating_mul(ticks))
    }
}

#[path = "stride/tests.rs"]
#[cfg(test)]
mod tests;

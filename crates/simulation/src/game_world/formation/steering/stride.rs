//! With a human seat, a mover no human client shows at unit zoom steps on
//! every `STRIDE`-th tick only and banks each skipped tick's movement in its
//! carry, so it covers the same ground in fewer, longer steps. Fighters and
//! anything on a screen (`visibility/views.rs`) step every tick.
//! A formation strides on its leader's phase, so an unseen group steps as one
//! block, and its targets are prepared, on one tick in four; in sixteen once
//! its leader waits for a route or has none left (`stride_of`).
use super::*;
use crate::game_world::agenda::Phase;

/// Reference ticks between two steps of an unseen mover (`WorldConfig::ticks`).
pub(crate) const STRIDE: u64 = 4;
/// Reference ticks between two steps of an unseen group whose leader waits
/// for its route or has finished it: it only settles into its slots around a
/// still anchor. On the owner's Anatolia 4 (99 AIs) about 70% of moving
/// groups wait, and half of the group steering was spent on them (#978); at
/// 250k units 87% of live groups had finished their route (#1189). Only the
/// waiting groups skip banking: their slots do not move at all.
pub(crate) const WAITING_STRIDE: u64 = 16;

type RestCredit = ((UnitKind, PlayerId, bool), u64);
/// Resting groups with their ranges of member indices, those indices, and
/// the groups that steer (`groups_that_sit_out`).
pub(super) type SittingGroups = (
    Vec<(EntityId, std::ops::Range<usize>)>,
    Vec<(usize, usize)>,
    Vec<EntityId>,
);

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
        let mut chased = std::mem::take(&mut self.combat.chased);
        chased.clear();
        chased.extend(self.combat.attackers.values().map(|a| a.target));
        chased.sort_unstable();
        chased.dedup();
        self.combat.chased = chased;
        movers.retain(|&id| {
            // A probe row keeps unwatched riders still too.
            let rides = self.lookup.get(&id).copied().is_some_and(|index| {
                !self.unwatched_still_unit(index) && self.ride(index, changed)
            });
            let park = rides || self.park_unseen(id, false);
            if park {
                let wake = self.rides.wake_of(id);
                let wake = wake.unwrap_or_else(|| self.sit_out_until_turn(id));
                self.agenda.schedule(Phase::Mover, id, wake);
            }
            !park
        });
    }

    /// Movers and groups the movement phase visited since the world began
    /// (#1524 W1: a unit nothing touches is not visited).
    pub fn movement_visits(&self) -> (u64, u64) {
        (
            self.agenda.visited(Phase::Mover),
            self.agenda.visited(Phase::Group),
        )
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
        for _ in 1..left {
            self.bank_rest(index, id, false);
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
            && self.unseen_bystander(index)
    }

    /// The stride of the unit or group led by `phase`: longer for a group
    /// whose leader waits for its route.
    pub(super) fn stride_of(&self, phase: EntityId) -> u64 {
        // A group whose route is done only settles into slots round a still
        // anchor, as one waiting for its route does: 87% of live groups at
        // 250k units (S3, #1189), every one unseen. It banks its walk.
        let done = self.formations.contains_key(&phase)
            && self
                .lookup
                .get(&phase)
                .is_some_and(|&index| self.units[index].order.is_none());
        if self.waits_for_route(phase) || done {
            WAITING_STRIDE
        } else {
            STRIDE
        }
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
            && self.combat.chased.binary_search(&id).is_err()
            && !self.seen_by_a_person(index)
    }

    /// Whether every steered member sits out, and their indices for banking.
    /// The caller discards the provisional indices if any member must step.
    pub(super) fn group_sits_out(
        &self,
        leader: EntityId,
        group: &Group,
        indices: &mut Vec<(usize, usize)>,
    ) -> bool {
        if self.vision.human_seats.is_empty() {
            return false;
        }
        let carrier = self.lookup.get(&leader).copied();
        let waiting = carrier.is_some_and(|index| self.waiting_for_route(index));
        let stride = if waiting || carrier.is_some_and(|index| self.units[index].order.is_none()) {
            WAITING_STRIDE
        } else {
            STRIDE
        };
        (carrier.is_some_and(|index| self.unwatched_still_unit(index))
            || !(self.tick.0 + u64::from(leader.0)).is_multiple_of(self.config.ticks(stride)))
            && group
                .members
                .iter()
                .enumerate()
                .filter(|(_, m)| !m.detached)
                .all(|(at, m)| {
                    // A member on this leader's phase has just passed its stride
                    // test above: only its own sight is left to ask (the repeated
                    // test was half of group preparation at 250k units, #978).
                    self.lookup.get(&m.id).is_some_and(|&index| {
                        let sits_out = if self.units[index].formation == Some(leader) {
                            self.unseen_bystander(index)
                        } else {
                            self.sits_out(index)
                        };
                        // A route that is still being planned has a stationary
                        // anchor and its members do not bank their slot walk.
                        if sits_out && !waiting {
                            indices.push((at, index));
                        }
                        sits_out
                    })
                })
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
        self.sits_out(index) && self.bank_rest(index, id, as_member)
    }

    /// Splits the unsettled groups that do not ride into those whose every
    /// steered member sits out, with their member indices, and those that
    /// steer. Each verdict only reads the world: decided on workers, then
    /// gathered in leader order (a serial pass at 7 ms a tick, #978).
    pub(super) fn groups_that_sit_out(&self, riding: &[EntityId]) -> SittingGroups {
        let candidates = self
            .formations
            .active
            .iter()
            .filter(|(leader, group)| !group.settled && riding.binary_search(leader).is_err())
            .collect::<Vec<_>>();
        let verdicts =
            crate::game_world::parallel::par_map_each(&candidates, |&(&leader, group)| {
                let mut found = Vec::new();
                self.group_sits_out(leader, group, &mut found)
                    .then_some(found)
            });
        let (mut resting, mut indices, mut steering) = (Vec::new(), Vec::new(), Vec::new());
        for (&(&leader, _), verdict) in candidates.iter().zip(verdicts) {
            match verdict {
                Some(found) => {
                    let start = indices.len();
                    indices.extend(found);
                    resting.push((leader, start..indices.len()));
                }
                None => steering.push(leader),
            }
        }
        (resting, indices, steering)
    }

    /// Removes the group members that sit out this tick and banks their
    /// walk. Banking writes carries only, never what `sits_out` reads, so
    /// every verdict is decided on workers first.
    pub(super) fn park_unseen_members(&mut self, movers: &mut Vec<EntityId>) {
        if self.vision.human_seats.is_empty() {
            return;
        }
        let sits = crate::game_world::parallel::par_map_each(movers, |id| {
            self.lookup
                .get(id)
                .is_some_and(|&index| self.sits_out(index))
        });
        let mut sits = sits.into_iter();
        movers.retain(|&id| {
            !(sits.next() == Some(true) && self.bank_rest(self.lookup[&id], id, true))
        });
    }

    /// Bank the groups that sit out, reusing their checked member indices.
    /// Each group credits its own members on a worker; the carriers and
    /// members of other groups are banked after, in leader order.
    pub(super) fn bank_resting_groups(
        &mut self,
        resting: Vec<(EntityId, std::ops::Range<usize>)>,
        indices: &[(usize, usize)],
    ) {
        if resting.is_empty() {
            return;
        }
        let mut groups = std::mem::take(&mut self.formations.active);
        let mut resting = resting.into_iter().peekable();
        let mut jobs = groups
            .iter_mut()
            .filter_map(|(id, group)| {
                let (_, range) = resting.next_if(|(leader, _)| leader == id)?;
                Some((*id, group, range, Vec::new()))
            })
            .collect::<Vec<_>>();
        crate::game_world::parallel::par_each_mut(&mut jobs, |(leader, group, range, others)| {
            self.group_work.members(group.members.len() as u64);
            let mut credits = Vec::new();
            self.credit_rest(
                *leader,
                group,
                &indices[range.clone()],
                others,
                &mut credits,
            );
        });
        let others = jobs
            .into_iter()
            .flat_map(|(_, _, _, others)| others)
            .collect::<Vec<_>>();
        self.formations.active = groups;
        for (index, id) in others {
            self.bank_rest(index, id, true);
        }
    }

    /// Adds a tick's walk to each steered member of `group`; the carrier and
    /// members of another group go to `others` for `bank_rest`.
    fn credit_rest(
        &self,
        leader: EntityId,
        group: &mut Group,
        indices: &[(usize, usize)],
        others: &mut Vec<(usize, EntityId)>,
        credits: &mut Vec<RestCredit>,
    ) {
        let pace = group.pace;
        for &(at, index) in indices {
            let member = &mut group.members[at];
            // A leader with an order of its own carries the group and banks
            // against that order; one without walks a slot like the rest.
            let carrier = member.id == leader && self.units[index].order.is_some();
            if carrier || self.units[index].formation != Some(leader) {
                others.push((index, member.id));
                continue;
            }
            let unit = &self.units[index].state;
            let on_road = !self.economy.roads.is_empty()
                && !unit.kind.is_naval()
                && self.economy.roads.contains(&unit.position.tile_floor());
            let key = (unit.kind, unit.player, on_road);
            let credit = match credits.iter().find(|(k, _)| *k == key) {
                Some(&(_, credit)) => credit,
                None => {
                    let own = self.movement_speed(unit.kind, unit.player);
                    let road = self.road_speed(unit.kind, unit.position, own);
                    let credit = super::super::matched_speed(pace, road);
                    credits.push((key, credit));
                    credit
                }
            };
            member.carry = member.carry.saturating_add(credit);
        }
    }

    /// Banks the slot walk the member `id` of `leader`'s group skips.
    fn bank_slot_walk(&mut self, index: usize, id: EntityId, leader: EntityId) -> bool {
        let unit = self.units[index].state;
        let own = self.movement_speed(unit.kind, unit.player);
        let road = self.road_speed(unit.kind, unit.position, own);
        let Some(group) = self.formations.get_mut(&leader) else {
            return false;
        };
        let Some(member) = group.member_index(id) else {
            return false;
        };
        let credit = super::super::matched_speed(group.pace, road);
        group.members[member].carry = group.members[member].carry.saturating_add(credit);
        true
    }

    /// Banks the movement the unit at `index` skips this tick.
    ///
    /// A leader carrying its group on its order sits in two lists: the
    /// movers' loop, where its order moves the anchor, and its group's
    /// steering, where it walks its own slot. Each banks its own part:
    /// `as_member` the slot walk, else the anchor. Banking the anchor in both
    /// moved a strided group 1.5 times as fast as its pace (parity test 3:
    /// first contact 12 s sooner, knights ahead of their archers); banking
    /// no slot walk left the leader trailing at a quarter pace (test 4).
    pub(crate) fn bank_rest(&mut self, index: usize, id: EntityId, as_member: bool) -> bool {
        let unit = self.units[index].state;
        // A formation member has no order of its own: it banks the credit
        // `formation_motion` would give it this tick. So does a leader that
        // walks its own slot without an order.
        if let Some(leader) = self.units[index].formation
            && (leader != id || self.units[index].order.is_none() || as_member)
        {
            return self.bank_slot_walk(index, id, leader);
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
        self.units.bank_speed_carry(index, banked)
    }
}

#[path = "stride/tests.rs"]
#[cfg(test)]
mod tests;

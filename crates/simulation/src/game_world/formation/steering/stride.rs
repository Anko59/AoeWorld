//! With a human seat, a mover no human client shows at unit zoom steps on
//! every `STRIDE`-th tick only and banks each skipped tick's movement in its
//! carry, so it covers the same ground in fewer, longer steps. Fighters and
//! anything on a screen (`visibility/views.rs`) step every tick.
//! A formation strides on its leader's phase, so an unseen group steps as one
//! block, and its targets are prepared, on one tick in four; in sixteen once
//! its leader waits for a route or has none left (`stride_of`).
use super::*;

/// Reference ticks between two steps of an unseen mover (`WorldConfig::ticks`).
pub(crate) const STRIDE: u64 = 4;
/// Reference ticks between two steps of an unseen group whose leader waits
/// for its route or has finished it: it only settles into its slots around a
/// still anchor. On the owner's Anatolia 4 (99 AIs) about 70% of moving
/// groups wait, and half of the group steering was spent on them (#978); at
/// 250k units 87% of live groups had finished their route (#1189). Only the
/// waiting groups skip banking: their slots do not move at all.
pub(crate) const WAITING_STRIDE: u64 = 16;

impl GameWorld {
    /// Removes the movers that sit out this tick, or ride (`ride.rs`), and
    /// returns them; riders moved this tick go to `changed`.
    pub(crate) fn park_unseen_movers(
        &mut self,
        movers: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) -> Vec<EntityId> {
        let mut parked = Vec::new();
        if self.vision.human_seats.is_empty() {
            return parked;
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
                parked.push(id);
            } else if let Some(&index) = self.lookup.get(&id)
                && soldier(self.units[index].state.kind)
                && !self.seen_by_a_person(index)
            {
                self.route_metrics.unwatched_soldier_steps[0] += 1;
            }
            !park
        });
        parked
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

    /// Whether every member the group steers sits out this tick; its targets
    /// then stay as they are, since its progress cannot move. Detached
    /// members fight or walk on their own and never read those targets.
    pub(crate) fn group_sits_out(&self, leader: EntityId, group: &Group) -> bool {
        !self.vision.human_seats.is_empty()
            && (self
                .lookup
                .get(&leader)
                .is_some_and(|&i| self.unwatched_still_unit(i))
                || !(self.tick.0 + u64::from(leader.0))
                    .is_multiple_of(self.config.ticks(self.stride_of(leader))))
            && group.members.iter().filter(|m| !m.detached).all(|m| {
                // A member on this leader's phase has just passed its stride
                // test above: only its own sight is left to ask (the repeated
                // test was half of group preparation at 250k units, #978).
                self.lookup.get(&m.id).is_some_and(|&index| {
                    if self.units[index].formation == Some(leader) {
                        self.unseen_bystander(index)
                    } else {
                        self.sits_out(index)
                    }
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

    /// `bank_rest` for every steered member of the resting group led by
    /// `leader`: one group lookup, and a member's credit computed once per
    /// kind, owner and road state. The steering banks all resting groups at
    /// once (`bank_resting_groups`); tests bank one.
    #[cfg(test)]
    pub(crate) fn bank_group_rest(&mut self, leader: EntityId) {
        let Some(mut group) = self.formations.remove(&leader) else {
            return;
        };
        let mut others = Vec::new();
        self.credit_rest(leader, &mut group, &mut others);
        self.formations.insert(leader, group);
        for (index, id) in others {
            self.bank_rest(index, id, true);
        }
    }

    /// `bank_group_rest` for every group in `resting`, with the group map
    /// taken once: one lookup a group, not one per helper (about 10k resting
    /// groups a tick at 250k units, #978).
    pub(crate) fn bank_resting_groups(&mut self, resting: &std::collections::BTreeSet<EntityId>) {
        let mut groups = std::mem::take(&mut self.formations);
        let mut others = Vec::new();
        for &leader in resting {
            let Some(group) = groups.get_mut(&leader) else {
                continue;
            };
            self.group_work.members(group.members.len() as u64);
            self.credit_rest(leader, group, &mut others);
        }
        self.formations = groups;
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
        others: &mut Vec<(usize, EntityId)>,
    ) {
        // A group waiting for its route holds a still anchor: its members'
        // slots do not move, so their skipped walk is not banked.
        if self
            .lookup
            .get(&leader)
            .is_some_and(|&index| self.waiting_for_route(index))
        {
            return;
        }
        let pace = group.pace;
        let mut credits = Vec::<((UnitKind, aoe_core::PlayerId, bool), u64)>::new();
        for member in group.members.iter_mut().filter(|m| !m.detached) {
            let Some(&index) = self.lookup.get(&member.id) else {
                continue;
            };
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

impl GameWorld {
    /// B3's measure: the members stepped this tick of each group whose
    /// leader is an unseen soldier, by plain or attack move.
    pub(super) fn count_unseen_group_steps(
        &mut self,
        resting: &std::collections::BTreeSet<EntityId>,
    ) {
        let mut steps = [0_u64; 2];
        for (leader, group) in &self.formations {
            if group.settled || resting.contains(leader) {
                continue;
            }
            if let Some(&index) = self.lookup.get(leader)
                && soldier(self.units[index].state.kind)
                && self.unseen_bystander(index)
            {
                steps[usize::from(group.attack_move)] += group.members.len() as u64;
            }
        }
        for (total, steps) in self.route_metrics.unwatched_soldier_steps[1..]
            .iter_mut()
            .zip(steps)
        {
            *total += steps;
        }
    }
}

#[path = "stride/tests.rs"]
#[cfg(test)]
mod tests;

/// Not a villager, fishing ship, trader or transport: what B3 would march.
pub(crate) fn soldier(kind: crate::UnitKind) -> bool {
    !crate::game_world::visibility::civilian(kind)
}

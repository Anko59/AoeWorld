//! An unwatched group nothing touches is not visited (#1524 W1). A riding
//! group between two placements, and a group sitting out its stride, doze:
//! they leave the active groups, so no per-tick pass over the groups or their
//! members (ride verdicts, sit-out checks, banking, anchor paces, detours,
//! arrivals) reads them, and the agenda wakes them on their next turn. An
//! order, a fight or the end of its carrier's route wakes one sooner
//! (`wake_parked_formation`), and a rider also an enemy or a view, through a
//! watch on the chunks of its contact ground (`contact`): a sitting-out group's turn comes within a
//! stride anyway, and subscribing it on every turn cost more than it saved.
//!
//! A dozing group stays dozing while its carrier marches the anchor
//! (`Formations::take`), and a wake off its turn only re-arms the next turn:
//! a rider is placed on its turn alone (`place_riding_groups`). A sitting-out
//! group banks the slot walk of every tick it dozed when it wakes, as it did
//! tick by tick before.
use super::parking::{Doze, Watch};
use super::*;
use crate::game_world::agenda::Phase;

impl GameWorld {
    /// Groups the movement phase visited since the world began, woken or
    /// active (the W1 row: a group nothing touches must stop costing).
    pub fn group_visits(&self) -> u64 {
        self.agenda.visited(Phase::Group)
    }

    /// Why the group `leader` would never be visited again, for the wake
    /// oracle: a dozing group needs a live wake that is not in the past.
    #[cfg(test)]
    pub(crate) fn group_wake_fault(&self, leader: EntityId) -> Option<&'static str> {
        self.formations.dozing(&leader)?;
        match self.agenda.due(Phase::Group, leader) {
            None => Some("its group dozes with no wake"),
            Some(due) if due < self.tick.0 => Some("its group's wake is in the past"),
            Some(_) => None,
        }
    }

    /// Why the carrier `leader` of a group with an order would never be
    /// stepped again, for the wake oracle: it is an active mover or a waiter,
    /// or sleeps on a live `Phase::Mover` wake that is not in the past and,
    /// when its group dozes as a rider, not later than the group's own.
    #[cfg(test)]
    pub(crate) fn carrier_wake_fault(&self, leader: EntityId) -> Option<&'static str> {
        if self.active_movers.contains(leader) || self.formations.waiting.contains(leader) {
            return None;
        }
        let Some(wake) = self.agenda.due(Phase::Mover, leader) else {
            // A carrier asleep on its group's clock (`sleeping_carriers`: an
            // anchor marched by the doze, or a column) has no alarm of its
            // own; the group's wake, checked by `group_wake_fault`, is its.
            let on_group_clock = self.formations.dozing(&leader).is_some_and(|doze| {
                doze.anchor
                    || self
                        .formations
                        .get(&leader)
                        .is_some_and(|g| g.column_since.is_some())
            });
            return (!on_group_clock).then_some("its carrier has no wake");
        };
        if wake < self.tick.0 {
            return Some("its carrier's wake is in the past");
        }
        let group = self.agenda.due(Phase::Group, leader);
        (self.formations.dozing_ride(&leader) && group.is_some_and(|due| wake > due))
            .then_some("its carrier sleeps past its group")
    }

    /// Whether `leader`'s group dozes as a rider (for the oracle's tests).
    #[cfg(test)]
    pub(crate) fn group_dozes_riding(&self, leader: EntityId) -> bool {
        self.formations.dozing_ride(&leader)
    }

    /// Groups whose doze ends this tick rejoin the active groups.
    pub(super) fn wake_due_groups(&mut self) {
        let mut due = Vec::new();
        if self.agenda.drain(Phase::Group, self.tick.0, &mut due) {
            for leader in due {
                if self.formations.dozing(&leader).is_some() {
                    self.wake_parked_formation(leader);
                }
            }
        }
    }

    /// Riders that keep riding doze until their next placement turn,
    /// staggered by leader as their turns are.
    pub(super) fn doze_riders(&mut self, riding: &[EntityId]) {
        for &leader in riding {
            let turn = self
                .config
                .ticks(super::group_ride::GROUP_RIDE_TICKS)
                .max(1);
            // Placed this tick: a rider on its due turn (`place_riding_groups`).
            if (self.tick.0 + u64::from(leader.0)).is_multiple_of(turn) {
                let attack = self.formations.get(&leader).is_some_and(|g| g.attack_move);
                let pass = if attack {
                    crate::game_world::Pass::RiderGroupsPlacedAttack
                } else {
                    crate::game_world::Pass::RiderGroupsPlacedPlain
                };
                self.passes.record(pass, 1);
            }
            let wake = self.next_turn(leader, turn);
            self.doze_group(leader, wake, self.tick.0, false, true);
        }
    }

    /// Groups that sit out this tick doze until their next stride turn. One
    /// with a detached member stays active: that member's detour is followed
    /// tick by tick (`rejoin_detached_members`).
    pub(super) fn doze_resting(&mut self, resting: &[EntityId]) {
        for &leader in resting {
            if self.formations[&leader].members.iter().any(|m| m.detached) {
                // It sits out this tick all the same: its walk is banked.
                self.bank_tick(leader);
                continue;
            }
            self.doze_until_turn(leader, self.tick.0);
        }
    }

    /// Groups that steered this tick only because it was their turn doze
    /// until the next, as they would sit out every tick before it. Called
    /// after the turn's engagement checks (`engage_formations`).
    pub(crate) fn doze_after_turn(&mut self) {
        for leader in std::mem::take(&mut self.formations.on_turn) {
            if self
                .formations
                .active
                .get(&leader)
                .is_some_and(|group| !group.settled && group.members.iter().all(|m| !m.detached))
            {
                self.doze_until_turn(leader, self.tick.0 + 1);
            }
        }
    }

    /// Dozes `leader`'s group until its next stride turn; it banks its slot
    /// walk from `since`, unless its route is still being planned.
    fn doze_until_turn(&mut self, leader: EntityId, since: u64) {
        let stride = self.config.ticks(self.stride_of(leader)).max(1);
        let wake = self.next_turn(leader, stride);
        // A route still being planned has a still anchor: no slot walk.
        let bank = !self.waits_for_route(leader);
        // Its turn comes within a stride: a view or an enemy waits for it,
        // with no watch to subscribe and drop on every turn.
        self.doze_group(leader, wake, since, bank, false);
    }

    /// The first tick after this one on `leader`'s phase of `turn`.
    fn next_turn(&self, leader: EntityId, turn: u64) -> u64 {
        let tick = self.tick.0;
        tick + turn - (tick + u64::from(leader.0)) % turn
    }

    /// Moves the active group `leader` out of the active groups until `wake`,
    /// banking its slot walk from `since` if `bank`. With `watch`, it watches
    /// the chunks of its contact ground (`contact_area`) for an enemy or a
    /// view.
    pub(super) fn doze_group(
        &mut self,
        leader: EntityId,
        wake: u64,
        since: u64,
        bank: bool,
        watch: bool,
    ) {
        let Some(group) = self.formations.active.get(&leader) else {
            return;
        };
        let Some(&carrier) = self.lookup.get(&leader) else {
            return;
        };
        let owner = self.units[carrier].state.player;
        // Only an attack move that steers wakes for an arrival. A column or a
        // plain march looks at its own turn, so it files under no chunk.
        let watch = if watch && !(group.attack_move && group.column_since.is_none()) {
            Some(Watch::sparse(owner, std::collections::BTreeSet::new()))
        } else if watch {
            let at = self.units[carrier].state.position.tile_floor();
            let mut bounds = TileRect::from_xywh(at.x, at.y, 1, 1);
            for member in &group.members {
                let Some(&index) = self.lookup.get(&member.id) else {
                    return;
                };
                let tile = self.units[index].state.position.tile_floor();
                bounds.min.x = bounds.min.x.min(tile.x);
                bounds.min.y = bounds.min.y.min(tile.y);
                bounds.max.x = bounds.max.x.max(tile.x + 1);
                bounds.max.y = bounds.max.y.max(tile.y + 1);
            }
            let area = self.contact_area(group, bounds);
            Some(Watch::area(owner, area))
        } else {
            None
        };
        // An unwatched rider with a ready route does not need a second
        // mover alarm just to march an invisible anchor between turns.
        // Leave an already striding carrier on its own paid alarm.
        let anchor = watch.is_some()
            && group.column_since.is_none()
            && self.active_movers.contains(leader)
            && !self.units[carrier].state.planning
            && self.units[carrier].order.is_some();
        if anchor {
            self.active_movers.remove(leader);
            self.agenda.cancel(Phase::Mover, leader);
        }
        let escort = group.column_since.is_some()
            && watch.is_some()
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&owner);
        let doze = Doze {
            escort,
            owner,
            since,
            bank,
            anchor,
        };
        self.formations.doze(leader, watch, doze);
        self.agenda.schedule(Phase::Group, leader, wake);
    }

    /// A group leaving its doze drops its wake and, if it sat out, banks the
    /// slot walk of the ticks it slept.
    pub(super) fn end_doze(&mut self, leader: EntityId, doze: Doze) {
        self.agenda.cancel(Phase::Group, leader);
        if doze.anchor
            && let Some(&carrier) = self.lookup.get(&leader)
            && let Some(group) = self.formations.get(&leader)
        {
            // The carrier took its normal step on entry. Pay only the
            // skipped ticks, including on an early wake due to contact.
            let elapsed = self.tick.0.saturating_sub(doze.since + 1);
            let credit = group.pace.0.saturating_mul(elapsed);
            if self.units.bank_speed_carry(carrier, credit) {
                self.formations.columns[13] += elapsed;
            }
        }
        if doze.bank {
            self.bank_slot_walks(leader, self.tick.0.saturating_sub(doze.since));
        }
    }

    /// Banks one tick of slot walk for a group that sits out awake.
    fn bank_tick(&mut self, leader: EntityId) {
        if !self.waits_for_route(leader) {
            self.bank_slot_walks(leader, 1);
        }
    }

    /// Adds `ticks` ticks of slot walk to each steered member's carry.
    fn bank_slot_walks(&mut self, leader: EntityId, ticks: u64) {
        if ticks == 0 {
            return;
        }
        let Some(group) = self.formations.get(&leader) else {
            return;
        };
        let pace = group.pace;
        let credits = group
            .members
            .iter()
            .enumerate()
            .filter(|(_, member)| !member.detached)
            .filter_map(|(at, member)| {
                let unit = &self.units[*self.lookup.get(&member.id)?].state;
                let own = self.movement_speed(unit.kind, unit.player);
                let road = self.road_speed(unit.kind, unit.position, own);
                Some((at, super::super::matched_speed(pace, road)))
            })
            .collect::<Vec<_>>();
        let Some(group) = self.formations.get_mut(&leader) else {
            return;
        };
        for (at, credit) in credits {
            let member = &mut group.members[at];
            member.carry = member.carry.saturating_add(credit.saturating_mul(ticks));
        }
    }
}

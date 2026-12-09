//! An unwatched group nothing touches is not visited (#1524 W1). A riding
//! group between two placements, and a group sitting out its stride, doze:
//! they leave the active groups, so no per-tick pass over the groups or their
//! members (ride verdicts, sit-out checks, banking, anchor paces, detours,
//! arrivals) reads them, and the agenda wakes them on their next turn. A
//! contact watch round the members wakes one sooner, as does an order, a view,
//! a fight or the end of its carrier's route (`wake_parked_formation`).
//!
//! A dozing group stays dozing while its carrier marches the anchor
//! (`Formations::take`), and a wake off its turn only re-arms the next turn:
//! a rider is placed on its turn alone (`place_riding_groups`). A sitting-out
//! group banks the slot walk of every tick it dozed when it wakes, as it did
//! tick by tick before.
use super::super::combat::look_chunks;
use super::parking::{Doze, Watch};
use super::*;
use crate::game_world::agenda::Phase;

/// The contact margin a rider watches round its members, as its eligibility
/// does (`group_ride::ATTACK_RIDE_CLEAR_TILES`).
const RIDE_MARGIN: i32 = group_ride::ATTACK_RIDE_CLEAR_TILES;

impl GameWorld {
    /// Groups the movement phase visited since the world began, woken or
    /// active (the W1 row: a group nothing touches must stop costing).
    pub fn group_visits(&self) -> u64 {
        self.agenda.visited(Phase::Group)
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
        let turn = self.config.ticks(group_ride::GROUP_RIDE_TICKS).max(1);
        for &leader in riding {
            let wake = self.next_turn(leader, turn);
            self.doze_group(leader, wake, false, RIDE_MARGIN);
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
            let stride = self.config.ticks(self.stride_of(leader)).max(1);
            let wake = self.next_turn(leader, stride);
            // A route still being planned has a still anchor: no slot walk.
            let bank = !self.waits_for_route(leader);
            let margin = if self.formations[&leader].attack_move {
                RIDE_MARGIN
            } else {
                0
            };
            self.doze_group(leader, wake, bank, margin);
        }
    }

    /// The first tick after this one on `leader`'s phase of `turn`.
    fn next_turn(&self, leader: EntityId, turn: u64) -> u64 {
        let tick = self.tick.0;
        tick + turn - (tick + u64::from(leader.0)) % turn
    }

    /// Moves the active group `leader` out of the active groups until `wake`,
    /// watching the chunks round its members (`margin` tiles beyond them)
    /// for an enemy or a view.
    fn doze_group(&mut self, leader: EntityId, wake: u64, bank: bool, margin: i32) {
        let Some(group) = self.formations.active.get(&leader) else {
            return;
        };
        let Some(&carrier) = self.lookup.get(&leader) else {
            return;
        };
        let owner = self.units[carrier].state.player;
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
        let area = TileRect::from_xywh(
            bounds.min.x - margin,
            bounds.min.y - margin,
            bounds.max.x - bounds.min.x + 2 * margin,
            bounds.max.y - bounds.min.y + 2 * margin,
        );
        let chunks = look_chunks(area, SPATIAL_CHUNK_TILES).collect();
        let since = self.tick.0;
        self.formations
            .doze(leader, Watch { owner, chunks }, Doze { since, bank });
        self.agenda.schedule(Phase::Group, leader, wake);
    }

    /// A group leaving its doze drops its wake and, if it sat out, banks the
    /// slot walk of the ticks it slept.
    pub(super) fn end_doze(&mut self, leader: EntityId, doze: Doze) {
        self.agenda.cancel(Phase::Group, leader);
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

//! A formation can wait off screen without taking steering, banking or combat
//! turns. Outstanding searches still get their ordinary scheduler budget.
use super::super::combat::look_chunks;
use super::*;
use crate::game_world::agenda::Phase;
use std::collections::BTreeSet;

mod index;
pub(crate) use index::Formations;
pub(super) use index::Watch;

/// The same contact margin the ride eligibility uses. Subscribe around every
/// member because a long file can reach well beyond the carrier's chunk.
const CONTACT_MARGIN: i32 = group_ride::ATTACK_RIDE_CLEAR_TILES;

impl GameWorld {
    pub fn formations_parked_total(&self) -> u64 {
        self.formations.parked_total
    }

    pub(super) fn group_park_watch(
        &self,
        group: &Group,
        carrier: usize,
        waiting: bool,
    ) -> Option<Watch> {
        let unit = &self.units[carrier];
        if group.breach.is_some() {
            return None;
        }
        if waiting {
            if !self.waiting_for_route(carrier)
                || unit
                    .order
                    .is_some_and(|o| o.waypoint.tile_floor() == o.target_tile)
                || unit
                    .planner
                    .as_ref()
                    .is_some_and(|p| p.has_route_continuation())
            {
                return None;
            }
        } else if !group.queue.is_empty() || group.anchor != group.destination {
            // A completed route can wait for its slots. Keep advancing queued
            // legs and recovering from failed routes even when unseen.
            return None;
        }
        let owner = unit.state.player;
        let mut needs_slots = waiting;
        let mut chunks = BTreeSet::new();
        for member in &group.members {
            let index = *self.lookup.get(&member.id)?;
            if member.detached || !self.unseen_bystander(index) {
                return None;
            }
            let unit = self.units[index].state;
            needs_slots |= !member.arrived || unit.moving;
            let at = unit.position.tile_floor();
            let area = TileRect::from_xywh(
                at.x - CONTACT_MARGIN,
                at.y - CONTACT_MARGIN,
                2 * CONTACT_MARGIN + 1,
                2 * CONTACT_MARGIN + 1,
            );
            for chunk in look_chunks(area, SPATIAL_CHUNK_TILES) {
                if chunks.insert(chunk)
                    && (self.enemies_present(&self.chunks.presence, chunk, owner)
                        || self.enemies_present(&self.vision.building_chunks, chunk, owner))
                {
                    return None;
                }
            }
        }
        // Let steering mark a formation that has finished all of its slots
        // as settled, so it sheds its wake subscriptions entirely.
        needs_slots.then_some(Watch { owner, chunks })
    }

    pub(super) fn park_formation(
        &mut self,
        id: EntityId,
        watch: Watch,
        waiting: bool,
        changed: &mut Vec<EntityId>,
    ) {
        if waiting {
            self.active_movers.remove(id);
        }
        for member in &self.formations.active[&id].members {
            let index = self.lookup[&member.id];
            let state = &mut self.units[index].state;
            // Automation can issue the next leg once the route ends. Keep the
            // slot itself pending for the next order, enemy, or camera wake.
            let stopping = !waiting && (state.moving || state.task == UnitTask::Moving);
            if stopping {
                state.moving = false;
                if state.task == UnitTask::Moving {
                    state.task = UnitTask::Idle;
                }
            }
            if stopping || state.previous_position != state.position {
                state.previous_position = state.position;
                changed.push(state.id);
            }
        }
        self.formations.park(id, watch, waiting);
    }

    pub(crate) fn wake_parked_formation(&mut self, leader: EntityId) {
        // The carrier keeps its own stride sleep: its walk is banked to it.
        self.agenda.cancel(Phase::Group, leader);
        if self.formations.wake(leader) {
            self.active_movers.insert(leader);
        }
    }

    /// A riding group just set on its slots leaves steering until its next
    /// turn (#1524 W1): parked with a contact watch round its members, woken
    /// by the agenda, or earlier by an enemy, a view or an order. Its carrier
    /// keeps marching the anchor on its stride. Before this, every riding
    /// group was judged again every tick.
    pub(super) fn park_riding_group(&mut self, leader: EntityId) {
        let Some(group) = self.formations.active.get(&leader) else {
            return;
        };
        let Some(&carrier) = self.lookup.get(&leader) else {
            return;
        };
        let owner = self.units[carrier].state.player;
        let mut chunks = BTreeSet::new();
        for member in &group.members {
            let Some(&index) = self.lookup.get(&member.id) else {
                return;
            };
            let at = self.units[index].state.position.tile_floor();
            let side = 2 * CONTACT_MARGIN + 1;
            let area =
                TileRect::from_xywh(at.x - CONTACT_MARGIN, at.y - CONTACT_MARGIN, side, side);
            chunks.extend(look_chunks(area, SPATIAL_CHUNK_TILES));
        }
        // Staggered by leader, as the turns were before: an army ordered on
        // one tick does not wake all on one tick.
        let turn = self.config.ticks(group_ride::GROUP_RIDE_TICKS).max(1);
        let wake = self.tick.0 + turn - (self.tick.0 + u64::from(leader.0)) % turn;
        self.formations.park_riding(leader, Watch { owner, chunks });
        self.agenda.schedule(Phase::Group, leader, wake);
    }

    /// Riding groups whose turn falls due rejoin steering (`agenda`).
    pub(super) fn wake_due_groups(&mut self) {
        let mut due = Vec::new();
        if self.agenda.drain(Phase::Group, self.tick.0, &mut due) {
            for leader in due {
                self.wake_parked_formation(leader);
            }
        }
    }

    /// Scalar movement clears its turn list after applying proposals. Keep
    /// carriers that were woken by a crossing during that apply for next tick.
    pub(crate) fn clear_formation_route_wakes(&mut self) {
        self.formations.woken_waiters.clear();
    }

    pub(crate) fn keep_woken_formation_routes(&mut self) {
        for leader in self.formations.woken_waiters.drain(..) {
            if self.lookup.get(&leader).is_some_and(|&index| {
                self.units[index].formation == Some(leader) && self.units[index].order.is_some()
            }) {
                self.active_movers.insert(leader);
            }
        }
    }

    pub(crate) fn wake_formation_of(&mut self, id: EntityId) {
        if self.formations.has_parked()
            && let Some(leader) = self.lookup.get(&id).and_then(|&i| self.units[i].formation)
        {
            self.wake_parked_formation(leader);
        }
    }

    pub(crate) fn wake_formations_by_arrival(&mut self, chunk: ChunkCoord, arrival: PlayerId) {
        let leaders = self
            .formations
            .watched_in(chunk)
            .filter_map(|(owner, id)| self.is_enemy(owner, arrival).then_some(id))
            .collect::<Vec<_>>();
        for leader in leaders {
            self.wake_parked_formation(leader);
        }
    }

    pub(crate) fn wake_formations_by_building(&mut self, footprint: TileRect, owner: PlayerId) {
        if self.formations.has_parked() {
            for chunk in look_chunks(footprint, SPATIAL_CHUNK_TILES) {
                self.wake_formations_by_arrival(chunk, owner);
            }
        }
    }

    pub(crate) fn wake_formations_in_view(&mut self, watched: TileRect) {
        if !self.formations.has_parked() {
            return;
        }
        let candidates = look_chunks(watched, SPATIAL_CHUNK_TILES)
            .flat_map(|chunk| self.formations.watched_in(chunk).map(|(_, id)| id))
            .collect::<BTreeSet<_>>();
        for leader in candidates {
            if self.formations[&leader].members.iter().any(|m| {
                let tile = self.units[self.lookup[&m.id]].state.position.tile_floor();
                watched.contains(tile)
            }) {
                self.wake_parked_formation(leader);
            }
        }
    }

    /// Seat or diplomatic changes can invalidate the parking proof without a
    /// single unit or building changing chunks.
    pub(crate) fn wake_parked_formations(&mut self, owner: Option<PlayerId>) {
        if !self.formations.has_parked() {
            return;
        }
        let leaders = self
            .formations
            .parked()
            .filter_map(|(player, id)| owner.is_none_or(|p| p == player).then_some(id))
            .collect::<Vec<_>>();
        for leader in leaders {
            self.wake_parked_formation(leader);
        }
    }
}

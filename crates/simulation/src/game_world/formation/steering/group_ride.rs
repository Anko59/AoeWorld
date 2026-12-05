//! An unwatched group with nothing to fight rides its path (#978 4.3, slice
//! 4c): it steps on a longer stride, and on its turn every member is set on
//! its slot along the group's path instead of steering towards it. An
//! attack-mover rides too while no enemy stands near (issue 1370 B3): its
//! look (`engage_formations`) still runs and breaks a member off on contact,
//! which ends the ride. Packed files, a group still forming and the end of
//! the path keep the full model; a slot that terrain or a building refuses
//! ends the ride.
use super::*;
use crate::game_world::formation::layout::Rotation;
use std::collections::BTreeSet;

/// Reference ticks between two placements of a riding group.
pub(crate) const GROUP_RIDE_TICKS: u64 = 16;
/// Path left before the end that is always stepped, so arrival is unchanged.
const LAST_STRETCH: i64 = 24 * 1024;
/// Tiles around an attack-moving group's leader, beyond its half width, that
/// must hold no enemy unit and no other player's building for it to ride:
/// past a soldier's sight, so a ride never skips a contact its look sees.
pub(super) const ATTACK_RIDE_CLEAR_TILES: i32 = 24;

/// The first failed eligibility or placement check owns the refusal. Only the
/// movement thread writes these diagnostic counts, outside canonical state.
#[derive(Clone, Copy)]
#[repr(usize)]
enum Refusal {
    NoHuman,
    ProbeStill,
    MissingCarrier,
    RouteWait,
    RouteDone,
    AttackMove,
    Breach,
    Packed,
    Forming,
    NearEnd,
    Enemy,
    Detached,
    MemberMissing,
    WatchedOrFighting,
    Deck,
    Terrain,
    Segment,
    Building,
}

const NAMES: [&str; Refusal::Building as usize + 1] = [
    "no_human",
    "probe_still",
    "missing_carrier",
    "route_wait",
    "route_done",
    "attack_move",
    "breach",
    "packed",
    "forming",
    "near_end",
    "enemy",
    "detached",
    "member_missing",
    "watched_or_fighting",
    "deck",
    "terrain",
    "segment",
    "building",
];
pub(crate) type RideRefusals = [u64; NAMES.len()];

impl GameWorld {
    /// Cumulative counts sampled at the ends of the game-score windows.
    pub fn group_ride_refusals(&self) -> impl Iterator<Item = (&'static str, u64)> {
        NAMES.into_iter().zip(self.ride_refusals)
    }

    pub(super) fn groups_that_ride(&mut self, changed: &mut Vec<EntityId>) -> BTreeSet<EntityId> {
        let mut riding = BTreeSet::new();
        let mut refusals = [0; NAMES.len()];
        let mut parked = Vec::new();
        for (&leader, group) in &self.formations.active {
            match self.can_group_ride(leader, group) {
                Ok(()) => {
                    riding.insert(leader);
                }
                Err(reason) => {
                    refusals[reason as usize] += 1;
                    if matches!(reason, Refusal::RouteWait | Refusal::RouteDone) {
                        let waiting = matches!(reason, Refusal::RouteWait);
                        if let Some(watch) =
                            self.group_park_watch(group, self.lookup[&leader], waiting)
                        {
                            parked.push((leader, watch, waiting));
                        }
                    }
                }
            }
        }
        for (total, count) in self.ride_refusals.iter_mut().zip(refusals) {
            *total += count;
        }
        for (leader, watch, waiting) in parked {
            self.park_formation(leader, watch, waiting, changed);
        }
        riding
    }

    #[cfg(test)]
    pub(crate) fn group_rides(&self, leader: EntityId, group: &Group) -> bool {
        !group.settled && self.can_group_ride(leader, group).is_ok()
    }

    fn can_group_ride(&self, leader: EntityId, group: &Group) -> Result<(), Refusal> {
        let carrier = self
            .lookup
            .get(&leader)
            .copied()
            .ok_or(Refusal::MissingCarrier)?;
        if self.vision.human_seats.is_empty() {
            Err(Refusal::NoHuman)
        } else if self.unwatched_still_unit(carrier) {
            Err(Refusal::ProbeStill)
        } else if self.units[carrier].order.is_none() {
            Err(Refusal::RouteDone)
        } else if self.units[carrier].state.planning {
            Err(Refusal::RouteWait)
        } else if group.attack_move {
            Err(Refusal::AttackMove)
        } else if group.breach.is_some() {
            Err(Refusal::Breach)
        } else if group.packing_files < group.members.len() {
            Err(Refusal::Packed)
        } else if group.progress - group.form_start < group.form_distance {
            Err(Refusal::Forming)
        } else if group.path.end() - group.progress <= LAST_STRETCH + i64::from(group.half_width) {
            Err(Refusal::NearEnd)
        } else if self.enemies_near_group(leader, group) {
            Err(Refusal::Enemy)
        } else {
            for member in &group.members {
                if member.detached {
                    return Err(Refusal::Detached);
                }
                let index = self
                    .lookup
                    .get(&member.id)
                    .copied()
                    .ok_or(Refusal::MemberMissing)?;
                if !self.unseen_bystander(index) {
                    return Err(Refusal::WatchedOrFighting);
                }
            }
            Ok(())
        }
    }

    /// Sets every member of `leader`'s riding group on its slot. False, with
    /// nothing moved, when a slot is refused: the group then steers.
    pub(crate) fn place_riding_group(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        match self.try_place_riding_group(leader, changed) {
            Ok(()) => true,
            Err(reason) => {
                self.ride_refusals[reason as usize] += 1;
                false
            }
        }
    }

    fn try_place_riding_group(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> Result<(), Refusal> {
        let group = self
            .formations
            .get(&leader)
            .ok_or(Refusal::MissingCarrier)?;
        let mut moves = Vec::with_capacity(group.members.len());
        for (at, member) in group.members.iter().enumerate() {
            let index = self
                .lookup
                .get(&member.id)
                .copied()
                .ok_or(Refusal::MemberMissing)?;
            let unit = self.units[index].state;
            let progress = (group.progress + i64::from(member.offset.y)).clamp(0, group.path.end());
            let mut cursor = member.cursor;
            let (point, heading) = group.path.point(progress, &mut cursor);
            let slot =
                Rotation::new(heading).oriented(point, WorldPosition::new(member.offset.x, 0));
            let (from, to) = (unit.position.tile_floor(), slot.tile_floor());
            if self.near_deck(slot) {
                return Err(Refusal::Deck);
            }
            if !self.body_position_clear(unit.kind, slot) {
                return Err(Refusal::Terrain);
            }
            if !matches!(
                self.unit_position_step_clear(unit.kind, unit.position, slot),
                Ok(true)
            ) {
                return Err(Refusal::Segment);
            }
            if !self.building_step_clear(from, to) {
                return Err(Refusal::Building);
            }
            moves.push((at, index, slot, progress, cursor));
        }
        let facing = group.facing;
        for (at, index, slot, progress, cursor) in moves {
            if let Some(group) = self.formations.get_mut(&leader) {
                let member = &mut group.members[at];
                member.progress = progress;
                member.cursor = cursor;
                member.target_progress = progress;
                member.target = slot;
                member.center = slot;
                member.carry = 0;
                member.blocked = 0;
                member.stalled = 0;
            }
            let before = self.units[index].state;
            let previous_tile = before.position.tile_floor();
            let stored = &mut self.units[index];
            stored.state.previous_position = before.position;
            stored.state.position = slot;
            stored.state.facing = facing;
            let after = stored.state;
            self.track_unit_step(after.id, previous_tile, &after);
            let bucket = ChunkCoord::from_position(slot);
            if self.units[index].bucket != bucket {
                self.move_bucket(index, bucket);
            }
            if previous_tile != slot.tile_floor() {
                self.update_unit_vision(after.id);
            }
            changed.push(after.id);
        }
        Ok(())
    }

    /// Whether an enemy unit, or another player's building, stands in a
    /// spatial chunk within `ATTACK_RIDE_CLEAR_TILES` of the group's reach.
    fn enemies_near_group(&self, leader: EntityId, group: &Group) -> bool {
        let Some(&index) = self.lookup.get(&leader) else {
            return true;
        };
        let unit = self.units[index].state;
        let at = unit.position.tile_floor();
        let reach = group
            .half_width
            .div_euclid(aoe_core::FIXED_SUBUNITS_PER_TILE)
            + ATTACK_RIDE_CLEAR_TILES;
        let rect = aoe_core::TileRect::new(
            TileCoord::new(at.x - reach, at.y - reach),
            TileCoord::new(at.x + reach + 1, at.y + reach + 1),
        );
        let size = aoe_core::SPATIAL_CHUNK_TILES;
        let units = (rect.min.y.div_euclid(size)..=(rect.max.y - 1).div_euclid(size)).any(|y| {
            (rect.min.x.div_euclid(size)..=(rect.max.x - 1).div_euclid(size)).any(|x| {
                self.enemies_present(
                    &self.chunks.presence,
                    aoe_core::ChunkCoord { x, y },
                    unit.player,
                )
            })
        });
        units
            || self
                .vision
                .building_chunks
                .others_in_chunks(rect, unit.player)
    }
}

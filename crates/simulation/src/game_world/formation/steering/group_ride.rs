//! An unwatched group with nothing to fight rides its path (#978 4.3, slice
//! 4c): it steps on a longer stride, and on its turn every member is set on
//! its slot along the group's path instead of steering towards it. An
//! attack-mover rides too while no enemy stands near any member (issue 1370
//! B3): its look still runs and breaks a member off on contact,
//! which ends the ride. Packed files, a group still forming and the end of
//! the path keep the full model; a slot that terrain or a building refuses
//! ends the ride.
use super::*;
use crate::game_world::formation::layout::Rotation;

/// Reference ticks between two placements of a riding group.
pub(crate) const GROUP_RIDE_TICKS: u64 = 16;
/// Path left before the end that is always stepped, so arrival is unchanged.
const LAST_STRETCH: i64 = 24 * 1024;
/// Clear margin around the group's bodies and landing slots, beyond a
/// soldier's sight. The chunk census can conservatively include more ground.
const ATTACK_RIDE_CLEAR_TILES: i32 = 24;

impl GameWorld {
    /// Whether the group led by `leader` rides: every member it steers is an
    /// unseen bystander and the group is formed, in open order and far from
    /// its end.
    pub(crate) fn group_rides(&self, leader: EntityId, group: &Group) -> bool {
        let Some(&index) = self.lookup.get(&leader) else {
            return false;
        };
        let carrier = &self.units[index];
        if self.vision.human_seats.is_empty()
            || self.unwatched_still_unit(index)
            || group.settled
            || group.breach.is_some()
            || group.packing_files < group.members.len()
            || group.progress - group.form_start < group.form_distance
            || group.path.end() - group.progress <= LAST_STRETCH + i64::from(group.half_width)
            || carrier.order.is_none()
            || carrier.state.planning
        {
            return false;
        }
        let at = carrier.state.position.tile_floor();
        let mut bounds = TileRect::from_xywh(at.x, at.y, 1, 1);
        if !group.attack_move
            && self.enemies_near_ride(
                bounds,
                ATTACK_RIDE_CLEAR_TILES + group.half_width / FIXED_SUBUNITS_PER_TILE,
                carrier.state.player,
            )
        {
            return false;
        }
        for member in &group.members {
            let Some(&index) = self.lookup.get(&member.id) else {
                return false;
            };
            if member.detached || !self.unseen_bystander(index) {
                return false;
            }
            if group.attack_move {
                include_tile(&mut bounds, self.units[index].state.position.tile_floor());
            }
        }
        !group.attack_move
            || !self.enemies_near_ride(bounds, ATTACK_RIDE_CLEAR_TILES, carrier.state.player)
    }

    /// Sets every member of `leader`'s riding group on its slot. False, with
    /// nothing moved, when a slot is refused: the group then steers.
    pub(crate) fn place_riding_group(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let Some(group) = self.formations.get(&leader) else {
            return false;
        };
        let anchor = group.anchor.tile_floor();
        let mut landing = TileRect::from_xywh(anchor.x, anchor.y, 1, 1);
        let mut moves = Vec::with_capacity(group.members.len());
        for (at, member) in group.members.iter().enumerate() {
            let Some(&index) = self.lookup.get(&member.id) else {
                return false;
            };
            let unit = self.units[index].state;
            let progress = (group.progress + i64::from(member.offset.y)).clamp(0, group.path.end());
            let mut cursor = member.cursor;
            let (point, heading) = group.path.point(progress, &mut cursor);
            let slot =
                Rotation::new(heading).oriented(point, WorldPosition::new(member.offset.x, 0));
            let (from, to) = (unit.position.tile_floor(), slot.tile_floor());
            if self.near_deck(slot)
                || !self.body_position_clear(unit.kind, slot)
                || !matches!(
                    self.unit_position_step_clear(unit.kind, unit.position, slot),
                    Ok(true)
                )
                || !self.building_step_clear(from, to)
            {
                return false;
            }
            if group.attack_move {
                if self.watched_tile(to) {
                    return false;
                }
                include_tile(&mut landing, from);
                include_tile(&mut landing, to);
            }
            moves.push((at, index, slot, progress, cursor));
        }
        // Placement uses the current census. An earlier placement can have
        // crossed a chunk boundary since this phase selected the riders.
        if group.attack_move
            && self.enemies_near_ride(
                landing,
                ATTACK_RIDE_CLEAR_TILES,
                self.units[self.lookup[&leader]].state.player,
            )
        {
            return false;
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
        true
    }

    /// Read the ordered tick's live chunk census, including enemy units and
    /// any other player's buildings within the clear margin.
    fn enemies_near_ride(&self, bounds: TileRect, margin: i32, player: PlayerId) -> bool {
        let rect = TileRect::new(
            TileCoord::new(bounds.min.x - margin, bounds.min.y - margin),
            TileCoord::new(bounds.max.x + margin, bounds.max.y + margin),
        );
        let size = aoe_core::SPATIAL_CHUNK_TILES;
        let units = (rect.min.y.div_euclid(size)..=(rect.max.y - 1).div_euclid(size)).any(|y| {
            (rect.min.x.div_euclid(size)..=(rect.max.x - 1).div_euclid(size)).any(|x| {
                self.enemies_present(&self.chunks.presence, aoe_core::ChunkCoord { x, y }, player)
            })
        });
        units || self.vision.building_chunks.others_in_chunks(rect, player)
    }
}

fn include_tile(bounds: &mut TileRect, tile: TileCoord) {
    bounds.min.x = bounds.min.x.min(tile.x);
    bounds.min.y = bounds.min.y.min(tile.y);
    bounds.max.x = bounds.max.x.max(tile.x + 1);
    bounds.max.y = bounds.max.y.max(tile.y + 1);
}

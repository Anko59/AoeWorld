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

/// Reference ticks between two placements of a riding group.
pub(crate) const GROUP_RIDE_TICKS: u64 = 16;
/// Path left before the end that is always stepped, so arrival is unchanged.
const LAST_STRETCH: i64 = 24 * 1024;
/// Tiles around an attack-moving group's leader, beyond its half width, that
/// must hold no enemy unit and no other player's building for it to ride:
/// past a soldier's sight, so a ride never skips a contact its look sees.
const ATTACK_RIDE_CLEAR_TILES: i32 = 24;

impl GameWorld {
    /// Whether the group led by `leader` rides: every member it steers is an
    /// unseen bystander and the group is formed, in open order and far from
    /// its end.
    pub(crate) fn group_rides(&self, leader: EntityId, group: &Group) -> bool {
        !self.vision.human_seats.is_empty()
            && !self
                .lookup
                .get(&leader)
                .is_some_and(|&i| self.unwatched_still_unit(i))
            && !group.settled
            && !group.attack_move
            && !self.enemies_near_group(leader, group)
            && group.breach.is_none()
            && group.packing_files >= group.members.len()
            && group.progress - group.form_start >= group.form_distance
            && group.path.end() - group.progress > LAST_STRETCH + i64::from(group.half_width)
            && self
                .lookup
                .get(&leader)
                .is_some_and(|&i| self.units[i].order.is_some() && !self.units[i].state.planning)
            && group.members.iter().all(|m| {
                !m.detached
                    && self
                        .lookup
                        .get(&m.id)
                        .is_some_and(|&i| self.unseen_bystander(i))
            })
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
        true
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

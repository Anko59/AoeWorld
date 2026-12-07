//! An unwatched group with nothing to fight rides its path (#978 4.3, B3):
//! it steps on a longer stride, and on its turn every member is set on its
//! slot (`Group::slot_offset`) instead of steering, a trailing member along
//! the path at the catch-up speed. The last stretch of a final leg ends by
//! placement on the final slots, as an aggregate nobody watches would. A
//! contact, or a slot that terrain or a building refuses, ends the ride.
use super::*;
use crate::game_world::formation::layout::Rotation;

/// Reference ticks between two placements of a riding group.
pub(crate) const GROUP_RIDE_TICKS: u64 = 16;
/// Path left before the end that is always stepped, so arrival is unchanged.
const LAST_STRETCH: i64 = 24 * 1024;
/// Clear margin around the group's bodies and landing slots, beyond a
/// soldier's sight. The chunk census can conservatively include more ground.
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
    Breach,
    NearEnd,
    Enemy,
    Detached,
    MemberMissing,
    WatchedOrFighting,
    LandingWatched,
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
    "breach",
    "near_end",
    "enemy",
    "detached",
    "member_missing",
    "watched_or_fighting",
    "landing_watched",
    "deck",
    "terrain",
    "segment",
    "building",
];
pub(crate) type RideRefusals = [u64; NAMES.len()];

/// A riding member's landing: its unit index, slot, path progress and cursor.
type RideMove = (usize, WorldPosition, i64, usize);

/// What an unwatched group does this tick instead of steering.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ride {
    /// Rides its path, set on its slots on its turn.
    Path,
    /// Ends its final leg: every member is set on its final slot now.
    Arrive,
}

impl GameWorld {
    /// Cumulative counts sampled at the ends of the game-score windows.
    pub fn group_ride_refusals(&self) -> impl Iterator<Item = (&'static str, u64)> {
        NAMES.into_iter().zip(self.ride_refusals)
    }

    pub(super) fn groups_that_ride(&mut self, changed: &mut Vec<EntityId>) -> Vec<EntityId> {
        let mut riding = Vec::new();
        let mut refusals = [0; NAMES.len()];
        let mut parked = Vec::new();
        // Each group's verdict only reads the world: decided on workers, then
        // counted and applied in carrier order.
        let groups: Vec<_> = self.formations.active.iter().collect();
        let verdicts = crate::game_world::parallel::par_map_each(&groups, |&(&leader, group)| {
            self.can_group_ride(leader, group).map_err(|reason| {
                let waiting = matches!(reason, Refusal::RouteWait);
                let watch = matches!(reason, Refusal::RouteWait | Refusal::RouteDone)
                    .then(|| self.group_park_watch(group, self.lookup[&leader], waiting))
                    .flatten();
                (reason, watch.map(|watch| (watch, waiting)))
            })
        });
        let mut arriving = Vec::new();
        let mut clashes = Vec::new();
        for (&(&leader, group), verdict) in groups.iter().zip(verdicts) {
            match verdict {
                Ok(Ride::Path) => riding.push(leader),
                Ok(Ride::Arrive) => arriving.push(leader),
                Err((reason, watch)) => {
                    if matches!(reason, Refusal::Enemy)
                        && group.attack_move
                        && self.clash_turn(leader)
                    {
                        clashes.push(leader);
                    }
                    refusals[reason as usize] += 1;
                    if let Some((watch, waiting)) = watch {
                        parked.push((leader, watch, waiting));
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
        // An unwatched army that meets an enemy fights as a held battle.
        for leader in clashes {
            self.hold_group_clash(&self.attached_members(leader));
        }
        // An arrived group steers no member: each stands on its final slot.
        for leader in arriving {
            self.place_arrived_group(leader, changed);
        }
        riding
    }

    #[cfg(test)]
    pub(crate) fn group_rides(&self, leader: EntityId, group: &Group) -> bool {
        !group.settled && self.can_group_ride(leader, group).is_ok()
    }

    fn can_group_ride(&self, leader: EntityId, group: &Group) -> Result<Ride, Refusal> {
        let carrier = self
            .lookup
            .get(&leader)
            .copied()
            .ok_or(Refusal::MissingCarrier)?;
        if self.vision.human_seats.is_empty() {
            Err(Refusal::NoHuman)
        } else if self.unwatched_still_unit(carrier) {
            Err(Refusal::ProbeStill)
        } else if self.units[carrier].state.planning {
            Err(Refusal::RouteWait)
        } else if group.breach.is_some() {
            Err(Refusal::Breach)
        } else {
            // On the last stretch of its final leg an unwatched group arrives
            // by placement (B3): steering a stretched file there stranded the
            // rear of an army in a one-tile forest pass. Another leg steers.
            let near_end =
                group.path.end() - group.progress <= LAST_STRETCH + i64::from(group.half_width);
            let done = self.units[carrier].order.is_none();
            let arrive = group.queue.is_empty()
                && if done {
                    group.anchor == group.destination
                } else {
                    near_end && group.path.points.last() == Some(&group.destination)
                };
            // A finished route whose members still settle arrives the same
            // way when its anchor stands at the destination: about 2k members
            // a tick on the asia-10 replay. One stopped short is refused.
            if done && !arrive {
                return Err(Refusal::RouteDone);
            }
            if near_end && !arrive {
                return Err(Refusal::NearEnd);
            }
            let at = self.units[carrier].state.position.tile_floor();
            let player = self.units[carrier].state.player;
            let mut bounds = TileRect::from_xywh(at.x, at.y, 1, 1);
            let margin = if group.attack_move {
                ATTACK_RIDE_CLEAR_TILES
            } else {
                ATTACK_RIDE_CLEAR_TILES + group.half_width / FIXED_SUBUNITS_PER_TILE
            };
            let carrier_chunks = ride_chunks(bounds, margin);
            if self.enemies_near_ride(carrier_chunks, player) {
                return Err(Refusal::Enemy);
            }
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
                if group.attack_move {
                    include_tile(&mut bounds, self.units[index].state.position.tile_floor());
                }
            }
            if group.attack_move {
                let chunks = ride_chunks(bounds, margin);
                if chunks != carrier_chunks && self.enemies_near_ride(chunks, player) {
                    return Err(Refusal::Enemy);
                }
            }
            Ok(if arrive { Ride::Arrive } else { Ride::Path })
        }
    }

    /// Sets every member of each due riding group on its slot, and drops a
    /// group a slot refuses from `riding`: it then steers. Each group's
    /// placement only reads the world, so it is decided on workers against
    /// the census before any of this tick's placements, then written in
    /// leader order (10.9 ms a tick on the tick thread before, #978).
    pub(crate) fn place_riding_groups(
        &mut self,
        riding: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) {
        let turn = self.config.ticks(GROUP_RIDE_TICKS);
        let due = riding
            .iter()
            .copied()
            .filter(|&leader| (self.tick.0 + u64::from(leader.0)).is_multiple_of(turn))
            .collect::<Vec<_>>();
        let plans =
            crate::game_world::parallel::par_map_each(&due, |&leader| self.riding_moves(leader));
        let mut refused = Vec::new();
        for (leader, plan) in due.into_iter().zip(plans) {
            match plan {
                Ok(moves) if self.landing_meets_enemy(leader, &moves) => {
                    self.ride_refusals[Refusal::Enemy as usize] += 1;
                    refused.push(leader);
                }
                Ok(moves) => self.apply_riding_moves(leader, moves, changed),
                Err(reason) => {
                    self.ride_refusals[reason as usize] += 1;
                    refused.push(leader);
                }
            }
        }
        riding.retain(|leader| refused.binary_search(leader).is_err());
    }

    /// An attack-mover's landing checked against the census as this tick's
    /// earlier placements left it: the plan saw it before any of them, and an
    /// enemy group placed since may stand in its range (review of #1523).
    fn landing_meets_enemy(&self, leader: EntityId, moves: &[RideMove]) -> bool {
        let Some(group) = self.formations.get(&leader) else {
            return false;
        };
        if !group.attack_move {
            return false;
        }
        let anchor = group.anchor.tile_floor();
        let mut landing = TileRect::from_xywh(anchor.x, anchor.y, 1, 1);
        for &(index, slot, _, _) in moves {
            include_tile(&mut landing, self.units[index].state.position.tile_floor());
            include_tile(&mut landing, slot.tile_floor());
        }
        let player = self.units[self.lookup[&leader]].state.player;
        self.enemies_near_ride(ride_chunks(landing, ATTACK_RIDE_CLEAR_TILES), player)
    }

    /// One group's placement now, as `place_riding_groups` makes it.
    #[cfg(test)]
    pub(crate) fn place_riding_group(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        match self.riding_moves(leader) {
            Ok(moves) => {
                self.apply_riding_moves(leader, moves, changed);
                true
            }
            Err(reason) => {
                self.ride_refusals[reason as usize] += 1;
                false
            }
        }
    }

    /// Where each member of `leader`'s riding group lands, or the first
    /// check its landing fails.
    fn riding_moves(&self, leader: EntityId) -> Result<Vec<RideMove>, Refusal> {
        let group = self
            .formations
            .get(&leader)
            .ok_or(Refusal::MissingCarrier)?;
        let anchor = group.anchor.tile_floor();
        let mut landing = TileRect::from_xywh(anchor.x, anchor.y, 1, 1);
        // What a member may catch up between two placements: up to 1.5 times
        // the group's pace (`matched_speed`), so a trailing file closes up.
        let ticks = i128::from(self.config.ticks(GROUP_RIDE_TICKS));
        let reach =
            (ticks * i128::from(group.pace.0) * 3 / (2 * i128::from(group.pace.1.max(1)))) as i64;
        let mut moves = Vec::with_capacity(group.members.len());
        for member in &group.members {
            let index = self
                .lookup
                .get(&member.id)
                .copied()
                .ok_or(Refusal::MemberMissing)?;
            let unit = self.units[index].state;
            // The slot steering aims at: a file slot, blended while forming.
            let offset = group.slot_offset(member);
            // A member behind its slot rides along the path towards it, as
            // fast as steering would let it catch up, keeping its file.
            let progress = (group.progress + i64::from(offset.y))
                .min(member.progress.saturating_add(reach))
                .clamp(0, group.path.end());
            let mut cursor = member.cursor;
            let (point, heading) = group.path.point(progress, &mut cursor);
            let slot = Rotation::new(heading).oriented(point, WorldPosition::new(offset.x, 0));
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
            if group.attack_move {
                if self.watched_tile(to) {
                    return Err(Refusal::LandingWatched);
                }
                include_tile(&mut landing, from);
                include_tile(&mut landing, to);
            }
            moves.push((index, slot, progress, cursor));
        }
        // Placement uses the current census. An earlier placement can have
        // crossed a chunk boundary since this phase selected the riders.
        if group.attack_move
            && self.enemies_near_ride(
                ride_chunks(landing, ATTACK_RIDE_CLEAR_TILES),
                self.units[self.lookup[&leader]].state.player,
            )
        {
            return Err(Refusal::Enemy);
        }
        Ok(moves)
    }

    fn apply_riding_moves(
        &mut self,
        leader: EntityId,
        moves: Vec<RideMove>,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(group) = self.formations.get_mut(&leader) else {
            return;
        };
        let facing = group.facing;
        for (member, &(_, slot, progress, cursor)) in group.members.iter_mut().zip(&moves) {
            member.progress = progress;
            member.cursor = cursor;
            member.target_progress = progress;
            member.target = slot;
            member.center = slot;
            member.carry = 0;
            member.blocked = 0;
            member.stalled = 0;
        }
        for (index, slot, _, _) in moves {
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
    }

    /// Sets every member of `leader`'s group not yet arrived on its final
    /// slot, arrived and idle; the group then ends as on any arrival. False,
    /// with nothing moved, when a slot is refused: the group then steers.
    fn place_arrived_group(&mut self, leader: EntityId, changed: &mut Vec<EntityId>) -> bool {
        let Some(group) = self.formations.get(&leader) else {
            return false;
        };
        let anchor = group.anchor.tile_floor();
        let mut landing = TileRect::from_xywh(anchor.x, anchor.y, 1, 1);
        let mut moves = Vec::with_capacity(group.members.len());
        for (at, member) in group.members.iter().enumerate() {
            if member.arrived {
                continue;
            }
            let Some(&index) = self.lookup.get(&member.id) else {
                return false;
            };
            let kind = self.units[index].state.kind;
            let goal = member.goal;
            include_tile(&mut landing, self.units[index].state.position.tile_floor());
            include_tile(&mut landing, goal.tile_floor());
            let reason = if self.near_deck(goal) {
                Some(Refusal::Deck)
            } else if !self.body_position_clear(kind, goal) {
                Some(Refusal::Terrain)
            } else if !self.building_step_clear(goal.tile_floor(), goal.tile_floor()) {
                Some(Refusal::Building)
            } else {
                None
            };
            if let Some(reason) = reason {
                self.ride_refusals[reason as usize] += 1;
                return false;
            }
            moves.push((at, index, goal));
        }
        // The verdict looked round the members where they stand; the final
        // slots can lie by an enemy the march has not yet met. A group never
        // lands among enemies: it steers there and fights (review of #1523).
        let player = self.units[self.lookup[&leader]].state.player;
        if self.enemies_near_ride(ride_chunks(landing, ATTACK_RIDE_CLEAR_TILES), player) {
            self.ride_refusals[Refusal::Enemy as usize] += 1;
            return false;
        }
        let Some(group) = self.formations.get_mut(&leader) else {
            return false;
        };
        let facing = group.facing;
        let end = group.path.end();
        for &(at, _, goal) in &moves {
            let member = &mut group.members[at];
            member.arrived = true;
            member.progress = end;
            member.target_progress = end;
            member.target = goal;
            member.center = goal;
            member.ideal = goal;
            member.carry = 0;
            member.blocked = 0;
            member.stalled = 0;
        }
        for (_, index, goal) in moves {
            let before = self.units[index].state;
            let previous_tile = before.position.tile_floor();
            let stored = &mut self.units[index];
            stored.state.previous_position = before.position;
            stored.state.position = goal;
            stored.state.facing = facing;
            stored.state.moving = false;
            stored.state.task = UnitTask::Idle;
            let after = stored.state;
            self.track_unit_step(after.id, previous_tile, &after);
            let bucket = ChunkCoord::from_position(goal);
            if self.units[index].bucket != bucket {
                self.move_bucket(index, bucket);
            }
            if previous_tile != goal.tile_floor() {
                self.update_unit_vision(after.id);
            }
            changed.push(after.id);
        }
        true
    }

    /// Read both parts of the ordered tick's live census for these chunks.
    fn enemies_near_ride(&self, (first, last): (ChunkCoord, ChunkCoord), player: PlayerId) -> bool {
        (first.y..=last.y).any(|y| {
            (first.x..=last.x).any(|x| {
                let chunk = ChunkCoord { x, y };
                self.enemies_present(&self.chunks.presence, chunk, player)
                    || self.vision.building_chunks.others(chunk, player)
            })
        })
    }
}

fn ride_chunks(bounds: TileRect, margin: i32) -> (ChunkCoord, ChunkCoord) {
    let size = aoe_core::SPATIAL_CHUNK_TILES;
    (
        ChunkCoord {
            x: (bounds.min.x - margin).div_euclid(size),
            y: (bounds.min.y - margin).div_euclid(size),
        },
        ChunkCoord {
            x: (bounds.max.x + margin - 1).div_euclid(size),
            y: (bounds.max.y + margin - 1).div_euclid(size),
        },
    )
}

fn include_tile(bounds: &mut TileRect, tile: TileCoord) {
    bounds.min.x = bounds.min.x.min(tile.x);
    bounds.min.y = bounds.min.y.min(tile.y);
    bounds.max.x = bounds.max.x.max(tile.x + 1);
    bounds.max.y = bounds.max.y.max(tile.y + 1);
}

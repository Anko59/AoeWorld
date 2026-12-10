//! An unwatched group with nothing to fight rides its path (#978 4.3, B3):
//! it steps on a longer stride, and on its turn every member is set on its
//! slot (`Group::slot_offset`) instead of steering, a trailing member along
//! the path at the catch-up speed. The last stretch of a final leg ends by
//! placement on the final slots, as an aggregate nobody watches would. A
//! contact (`contact`) ends the ride; a slot that terrain or a building
//! refuses does not: its member lands as near as it can (`landing`).
use super::contact::Contact;
use super::*;
use crate::game_world::formation::detach::DETACH_AFTER;
use crate::game_world::formation::layout::Rotation;

/// Reference ticks between two placements of a riding group.
pub(crate) const GROUP_RIDE_TICKS: u64 = 16;
/// Path left before the end that is always stepped, so arrival is unchanged.
const LAST_STRETCH: i64 = 24 * 1024;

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
    EnemyBuilding,
    Detached,
    MemberMissing,
    WatchedOrFighting,
    LandingWatched,
    Deck,
    Terrain,
    Building,
    /// Its last placement was refused: it steers for one ride turn.
    Refused,
}

const NAMES: [&str; Refusal::Refused as usize + 1] = [
    "no_human",
    "probe_still",
    "missing_carrier",
    "route_wait",
    "route_done",
    "breach",
    "near_end",
    "enemy",
    "enemy_building",
    "detached",
    "member_missing",
    "watched_or_fighting",
    "landing_watched",
    "deck",
    "terrain",
    "building",
    "refused",
];
pub(crate) type RideRefusals = [u64; NAMES.len()];

/// A riding member's landing: its unit index, slot, path progress, cursor,
/// and whether it waits where it stands.
type RideMove = (usize, WorldPosition, i64, usize, bool);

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
                    if matches!(reason, Refusal::Enemy | Refusal::EnemyBuilding)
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
        self.hold_group_clashes(&clashes);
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
        } else if self.tick.0 < group.rides_from {
            Err(Refusal::Refused)
        } else {
            // A final leg's last stretch ends by placement (B3); others steer.
            let near_end =
                group.path.end() - group.progress <= LAST_STRETCH + i64::from(group.half_width);
            let done = self.units[carrier].order.is_none();
            let arrive = group.queue.is_empty()
                && if done {
                    group.anchor == group.destination
                } else {
                    near_end && group.path.points.last() == Some(&group.destination)
                };
            // A march to a breach rides like any other; its last stretch
            // steers, so its members meet the wall awake.
            if group.breach.is_some() && (near_end || done) {
                return Err(Refusal::Breach);
            }
            // A finished route arrives so too, unless it stopped short.
            if done && !arrive {
                return Err(Refusal::RouteDone);
            }
            if near_end && !arrive {
                return Err(Refusal::NearEnd);
            }
            let at = self.units[carrier].state.position.tile_floor();
            let player = self.units[carrier].state.player;
            let mut bounds = TileRect::from_xywh(at.x, at.y, 1, 1);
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
                include_tile(&mut bounds, self.units[index].state.position.tile_floor());
            }
            self.clear_of_contact(group, bounds, player)?;
            Ok(if arrive { Ride::Arrive } else { Ride::Path })
        }
    }

    /// Sets each due riding group on its slots; a refused group leaves
    /// `riding`. Decided on workers, written in leader order.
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
            match plan.and_then(|moves| self.landing_clear(leader, &moves).map(|()| moves)) {
                Ok(moves) => self.apply_riding_moves(leader, moves, changed),
                Err(reason) => {
                    self.ride_refusals[reason as usize] += 1;
                    refused.push(leader);
                }
            }
        }
        // A refused group steers until its next placement turn: riding
        // again at once would doze it to a turn that fails the same way.
        let until = self.tick.0 + turn;
        for leader in &refused {
            if let Some(group) = self.formations.get_mut(leader) {
                group.rides_from = until;
            }
        }
        riding.retain(|leader| refused.binary_search(leader).is_err());
    }

    /// An attack-mover's landing against the census this tick's earlier
    /// placements left: an enemy placed since may stand in contact.
    fn landing_clear(&self, leader: EntityId, moves: &[RideMove]) -> Result<(), Refusal> {
        let Some(group) = self.formations.get(&leader).filter(|g| g.attack_move) else {
            return Ok(());
        };
        let anchor = group.anchor.tile_floor();
        let mut landing = TileRect::from_xywh(anchor.x, anchor.y, 1, 1);
        for &(index, slot, ..) in moves {
            include_tile(&mut landing, self.units[index].state.position.tile_floor());
            include_tile(&mut landing, slot.tile_floor());
        }
        let player = self.units[self.lookup[&leader]].state.player;
        self.clear_of_contact(group, landing, player)
    }

    /// One group's placement now, as `place_riding_groups` makes it.
    #[cfg(test)]
    pub(crate) fn place_riding_group(
        &mut self,
        leader: EntityId,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        match self
            .riding_moves(leader)
            .and_then(|moves| self.landing_clear(leader, &moves).map(|()| moves))
        {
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
        let ticks = u128::from(self.config.ticks(GROUP_RIDE_TICKS));
        let mut moves: Vec<RideMove> = Vec::with_capacity(group.members.len());
        for member in &group.members {
            let index = self
                .lookup
                .get(&member.id)
                .copied()
                .ok_or(Refusal::MemberMissing)?;
            let unit = self.units[index].state;
            // What it may catch up between two placements, as steering lets
            // it (`matched_speed`): up to 1.5 times the group's pace, never
            // faster than it walks. So a trailing file closes up.
            let own = self.movement_speed(unit.kind, unit.player);
            let reach =
                (ticks * u128::from(matched_speed(group.pace, own)) / u128::from(FRACTION)) as i64;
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
            if self.near_deck(slot) {
                return Err(Refusal::Deck);
            }
            // A member that cannot land on its slot this turn lands short of
            // it (`short_landing`) and the group rides on: a refusal made
            // every member steer for a turn, and failed again on the next.
            // One walled in re-forms on the path's side once it waited as
            // long as steering lets a blocked member try.
            let taken = moves.iter().map(|&(_, to, ..)| to);
            let (to, progress, cursor, stuck) = if self.slot_landing_clear(unit, slot, reach) {
                (slot, progress, cursor, false)
            } else if let Some((to, progress, cursor)) =
                self.short_landing(group, member, (slot, point, progress), reach, taken.clone())
            {
                (to, progress, cursor, false)
            } else if let Some(to) = (member.blocked >= DETACH_AFTER)
                .then(|| self.rejoin_landing(unit.kind, slot, point, taken))
                .flatten()
            {
                (to, progress, cursor, false)
            } else {
                (unit.position, member.progress, member.cursor, true)
            };
            if group.attack_move && self.watched_tile(to.tile_floor()) {
                return Err(Refusal::LandingWatched);
            }
            moves.push((index, to, progress, cursor, stuck));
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
        for (member, &(_, slot, progress, cursor, stuck)) in group.members.iter_mut().zip(&moves) {
            member.progress = progress;
            member.cursor = cursor;
            member.target_progress = progress;
            member.target = slot;
            member.center = slot;
            member.carry = 0;
            // Reference ticks waited, as steering counts a blocked member's.
            member.blocked = if stuck {
                member.blocked.saturating_add(GROUP_RIDE_TICKS as u16)
            } else {
                0
            };
            member.stalled = 0;
        }
        for (index, slot, ..) in moves {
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

    /// Sets each unarrived member on its final slot, arrived and idle. False,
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
            let mut goal = member.goal;
            let reason = if self.near_deck(goal) {
                Some(Refusal::Deck)
            } else if !self.body_position_clear(kind, goal) {
                Some(Refusal::Terrain)
            } else if !self.building_step_clear(goal.tile_floor(), goal.tile_floor()) {
                Some(Refusal::Building)
            } else {
                None
            };
            // A final slot in a wood or a building: the member stands beside
            // it (`landing`), as steering would leave it after a long stall,
            // or as far towards it as open ground lets it walk.
            let taken = moves.iter().map(|&(_, _, to)| to);
            let stands = self.units[index].state.position;
            match reason {
                Some(Refusal::Terrain | Refusal::Building) => {
                    goal = self
                        .beside_final_slot(kind, goal, group.destination, taken.clone())
                        .or_else(|| {
                            let walk = self.partway_landing(kind, (stands, goal), i64::MAX, taken);
                            walk.map(|(to, _)| to)
                        })
                        .unwrap_or(stands);
                }
                Some(reason) => {
                    self.ride_refusals[reason as usize] += 1;
                    return false;
                }
                None => {}
            }
            include_tile(&mut landing, self.units[index].state.position.tile_floor());
            include_tile(&mut landing, goal.tile_floor());
            moves.push((at, index, goal));
        }
        // Never land among enemies at the final slots: steer there and fight.
        let player = self.units[self.lookup[&leader]].state.player;
        if let Err(reason) = self.clear_of_contact(group, landing, player) {
            self.ride_refusals[reason as usize] += 1;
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

    /// No enemy in contact with a group whose members stand or land on
    /// `bounds` (`contact`).
    fn clear_of_contact(
        &self,
        group: &Group,
        bounds: TileRect,
        player: PlayerId,
    ) -> Result<(), Refusal> {
        match self.contact_in(self.contact_area(group, bounds), player) {
            None => Ok(()),
            Some(Contact::Unit) => Err(Refusal::Enemy),
            Some(Contact::Building) => Err(Refusal::EnemyBuilding),
        }
    }
}

fn include_tile(bounds: &mut TileRect, tile: TileCoord) {
    bounds.min.x = bounds.min.x.min(tile.x);
    bounds.min.y = bounds.min.y.min(tile.y);
    bounds.max.x = bounds.max.x.max(tile.x + 1);
    bounds.max.y = bounds.max.y.max(tile.y + 1);
}

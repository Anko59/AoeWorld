//! An unwatched group with nothing to fight rides its path (#978 4.3, B3):
//! on its turn every member is set on its slot instead of steering. A
//! contact (`contact`) ends the ride. A refused slot lands as near as it can.
use super::contact::{BUILDING_REACH_TILES, Contact};
use super::landing::Taken;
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
pub(super) enum Refusal {
    NoHuman,
    ProbeStill,
    MissingCarrier,
    RouteWait,
    RouteDone,
    Breach,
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

/// `terrain` and `building` count members the arrival set beside a final slot
/// in a wood or a building; every other name is a refusal.
const NAMES: [&str; Refusal::Refused as usize + 1] = [
    "no_human",
    "probe_still",
    "missing_carrier",
    "route_wait",
    "route_done",
    "breach",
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

/// A riding member's landing: index, slot, progress, cursor, waits here.
pub(super) type RideMove = (usize, WorldPosition, i64, usize, bool);

/// What an unwatched group does this tick instead of steering.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ride {
    /// Rides its path, set on its slots on its turn.
    Path,
    /// Ends its final leg: every member is set on its final slot now.
    Arrive,
}

impl GameWorld {
    /// Cumulative refusal counts.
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
        // Groups whose contact state flips: (leader, in contact).
        let mut contacts = Vec::new();
        for (&(&leader, group), verdict) in groups.iter().zip(verdicts) {
            match verdict {
                Ok((ride, bypass)) => {
                    self.route_metrics.buildings_passed += u64::from(bypass);
                    if group.in_contact {
                        contacts.push((leader, false));
                    }
                    match ride {
                        Ride::Path => riding.push(leader),
                        Ride::Arrive => arriving.push(leader),
                    }
                }
                Err((reason, watch)) => {
                    if matches!(reason, Refusal::Enemy | Refusal::EnemyBuilding) {
                        if !group.in_contact {
                            contacts.push((leader, true));
                        }
                        if group.attack_move && self.clash_turn(leader) {
                            if matches!(reason, Refusal::EnemyBuilding)
                                && self.contact_covers_clash(group)
                            {
                                self.passes
                                    .record(crate::game_world::Pass::ClashLooksSkipped, 1);
                            } else {
                                clashes.push(leader);
                            }
                        }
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
        for (leader, in_contact) in contacts {
            if let Some(group) = self.formations.get_mut(&leader) {
                group.in_contact = in_contact;
            }
        }
        for (leader, watch, waiting) in parked {
            self.park_formation(leader, watch, waiting, changed);
        }
        // An unwatched army that meets an enemy fights as a held battle.
        self.hold_group_clashes(&clashes);
        // An arrived group steers no member: each stands on its final slot.
        let mut grounds = slots::Grounds::default();
        for leader in arriving {
            self.place_arrived_on(leader, changed, &mut grounds);
        }
        riding
    }

    #[cfg(test)]
    pub(crate) fn group_rides(&self, leader: EntityId, group: &Group) -> bool {
        !group.settled && self.can_group_ride(leader, group).is_ok()
    }

    fn can_group_ride(&self, leader: EntityId, group: &Group) -> Result<(Ride, bool), Refusal> {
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
            // A final leg's last stretch ends by placement (B3); a joint's or a
            // queued leg's rides on along the path. Near the end, a breach
            // march steers.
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
            // A leg joint or a queued leg's last stretch rides on: members are
            // set along the path up to its end, and the carrier's next piece
            // or leg continues it.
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
            let bypass = self.clear_of_contact(group, bounds, player)?;
            Ok((if arrive { Ride::Arrive } else { Ride::Path }, bypass))
        }
    }

    /// Sets each due riding group on its slots; a refused group leaves
    /// `riding`. Decided on workers, written in leader order.
    pub(crate) fn place_riding_groups(
        &mut self,
        riding: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) {
        let due = riding
            .iter()
            .copied()
            .filter(|&leader| {
                let turn = self.config.ticks(GROUP_RIDE_TICKS);
                (self.tick.0 + u64::from(leader.0)).is_multiple_of(turn)
            })
            .collect::<Vec<_>>();
        let plans =
            crate::game_world::parallel::par_map_each(&due, |&leader| self.riding_moves(leader));
        let mut refused = Vec::new();
        for (leader, plan) in due.into_iter().zip(plans) {
            match plan.and_then(|moves| self.landing_clear(leader, &moves).map(|()| moves)) {
                Ok(moves) => self.apply_riding_moves(leader, moves, changed),
                Err(reason) => {
                    self.ride_refusals[reason as usize] += 1;
                    if matches!(reason, Refusal::Enemy | Refusal::EnemyBuilding)
                        && let Some(group) = self.formations.get_mut(&leader)
                    {
                        group.in_contact = true;
                    }
                    refused.push(leader);
                }
            }
        }
        // A refused group steers until its next placement turn: riding
        // again at once would doze it to a turn that fails the same way.
        // Refusal restores the ordinary tactical response time.
        let until = self.tick.0 + self.config.ticks(GROUP_RIDE_TICKS);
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
        self.clear_of_contact(group, landing, player).map(|_| ())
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
        let mut speeds = self.member_speeds();
        let mut moves: Vec<RideMove> = Vec::with_capacity(group.members.len());
        let mut taken = Taken::default();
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
            let own = self.member_pace(group, &unit, speeds(unit.kind, unit.player));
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
            let (to, progress, cursor, stuck) = if self.slot_landing_clear(unit, slot, reach) {
                (slot, progress, cursor, false)
            } else if let Some((to, progress, cursor)) =
                self.short_landing(group, member, (slot, point, progress), reach, &taken)
            {
                (to, progress, cursor, false)
            } else if let Some(to) = (member.blocked >= DETACH_AFTER)
                .then(|| self.rejoin_landing(unit.kind, slot, point, &taken))
                .flatten()
            {
                (to, progress, cursor, false)
            } else {
                (unit.position, member.progress, member.cursor, true)
            };
            if group.attack_move && self.watched_tile(to.tile_floor()) {
                return Err(Refusal::LandingWatched);
            }
            taken.push(to);
            moves.push((index, to, progress, cursor, stuck));
        }
        Ok(moves)
    }

    pub(super) fn apply_riding_moves(
        &mut self,
        leader: EntityId,
        moves: Vec<RideMove>,
        changed: &mut Vec<EntityId>,
    ) {
        let mut placed = Vec::new();
        self.place_riding_moves(leader, moves, &mut placed);
        let strides = self.set_places(placed, changed);
        self.track_strides(&strides);
    }

    /// Sets the members on their places, side by side: each stands in one
    /// column, so no two workers write the same record.
    pub(super) fn set_places(
        &mut self,
        mut placed: Vec<(usize, (WorldPosition, crate::Facing))>,
        changed: &mut Vec<EntityId>,
    ) -> Vec<crate::game_world::wildlife::Stride> {
        placed.sort_unstable_by_key(|p| p.0);
        let strides = self.units.each_at(&placed, |stored, &(slot, facing)| {
            let before = stored.state.position;
            stored.state.previous_position = before;
            stored.state.position = slot;
            stored.state.facing = facing;
            crate::game_world::wildlife::Stride {
                index: 0,
                from: before.tile_floor(),
                cell_slot: stored.wildlife_slot,
                bucket: stored.bucket,
                group: stored.formation,
                after: stored.state,
            }
        });
        let mut strides = strides;
        for (stride, (index, _)) in strides.iter_mut().zip(placed) {
            stride.index = index;
            self.units.report(stride.after.id);
            changed.push(stride.after.id);
        }
        strides
    }

    /// Files the members' new places in `placed`: every column's are set
    /// together, and the indexes that hold bodies by place learn them once.
    pub(super) fn place_riding_moves(
        &mut self,
        leader: EntityId,
        moves: Vec<RideMove>,
        placed: &mut Vec<(usize, (WorldPosition, crate::Facing))>,
    ) {
        let Some(group) = self.formations.get_mut(&leader) else {
            return;
        };
        let interval = group.column_since.map_or(GROUP_RIDE_TICKS as u16, |since| {
            u16::try_from(self.tick.0.saturating_sub(since))
                .unwrap_or(u16::MAX)
                .saturating_mul(self.config.reference_ticks_per_tick())
        });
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
                member.blocked.saturating_add(interval)
            } else {
                0
            };
            member.stalled = 0;
        }
        placed.extend(moves.into_iter().map(|m| (m.0, (m.1, facing))));
    }

    /// A true result counts a distant building passed on
    /// the march. Defenders still interrupt at the full contact distance.
    pub(super) fn clear_of_contact(
        &self,
        group: &Group,
        bounds: TileRect,
        player: PlayerId,
    ) -> Result<bool, Refusal> {
        // A plain move reads no enemy: a hit or an order wakes it.
        if !group.attack_move {
            return Ok(false);
        }
        match self.contact_in(self.contact_area(group, bounds), player) {
            None => Ok(false),
            Some(Contact::Unit) => Err(Refusal::Enemy),
            Some(Contact::Building)
                if group.breach.is_none()
                    && !self.vision.human_seats.contains(&player)
                    && !self.enemy_buildings_near(
                        TileRect::from_xywh(
                            bounds.min.x - BUILDING_REACH_TILES,
                            bounds.min.y - BUILDING_REACH_TILES,
                            bounds.width() + 2 * BUILDING_REACH_TILES,
                            bounds.height() + 2 * BUILDING_REACH_TILES,
                        ),
                        player,
                    ) =>
            {
                Ok(true)
            }
            Some(Contact::Building) => Err(Refusal::EnemyBuilding),
        }
    }
}

pub(super) fn include_tile(bounds: &mut TileRect, tile: TileCoord) {
    bounds.min.x = bounds.min.x.min(tile.x);
    bounds.min.y = bounds.min.y.min(tile.y);
    bounds.max.x = bounds.max.x.max(tile.x + 1);
    bounds.max.y = bounds.max.y.max(tile.y + 1);
}

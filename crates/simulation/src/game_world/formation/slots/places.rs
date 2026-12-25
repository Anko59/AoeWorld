//! Turns the slots of a laid out block into places on the actual ground.
use super::overflow::Refused;
use super::*;
use crate::game_world::movement_step::settling::GIVE_UP_AFTER_TICKS;
use std::collections::{BTreeSet, VecDeque};

/// Places already given, by tile.
pub(super) type Given = BTreeMap<TileCoord, Vec<Place>>;

pub(super) struct Place {
    at: WorldPosition,
    radius: i32,
    hold: Hold,
}

/// How firmly a place is held against a comrade who cannot leave the ground
/// it stands on.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    /// Given in this round to the member of this index, who can get another.
    Round(usize),
    /// Another member's from before, still on its way there.
    Before,
    /// Somebody stays there, or found no room and heads there all the same.
    Stays,
}

impl Place {
    fn overlaps(&self, point: WorldPosition, radius: i32) -> bool {
        path::squared(point, self.at) < i64::from(radius + self.radius + 8).pow(2)
    }
}

fn tiles_around(tile: TileCoord) -> impl Iterator<Item = TileCoord> {
    (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| TileCoord::new(tile.x + dx, tile.y + dy)))
}

impl GameWorld {
    /// Members whose own slot is usable keep it. Only then do the others get
    /// ground: beside their slot, or else around the goal. Served in one
    /// round, a blocked flank took the open slots of the comrades after it.
    /// Returns the members for whom there was no room at all.
    pub(super) fn give_places(
        &self,
        group: &mut Group,
        assignments: Vec<(usize, WorldPosition)>,
        largest: UnitKind,
        mut given: Given,
        shared: &mut Grounds,
    ) -> BTreeSet<usize> {
        let goal_at = group.destination;
        let first = &self.units[self.lookup[&group.members[0].id]];
        let (player, leader) = (first.state.player, first.formation);
        let mut displaced = VecDeque::new();
        for (at, offset) in assignments {
            self.group_work.members(1);
            let kind = self.units[self.lookup[&group.members[at].id]].state.kind;
            let desired = layout::oriented(goal_at, offset, group.heading);
            // A slot beyond water or a wall that cuts it off from the
            // destination would send its member on a long detour: pull it
            // back along the line to the last point it can reach directly.
            let base = self.slot_reach(kind, goal_at, desired);
            if base == desired && self.place_free(group, kind, base, &given) {
                self.give_place(group, at, offset, base, Hold::Round(at), &mut given);
            } else {
                displaced.push_back((at, offset, kind, base));
            }
        }
        // The ground the widest body can walk serves everybody. Where that is
        // full, a narrower one still gets what only it can reach.
        let mut grounds = vec![overflow::Overflow::new(largest, goal_at.tile_floor())];
        let mut without_room = BTreeSet::new();
        while let Some((at, offset, kind, base)) = displaced.pop_front() {
            let found = SLOT_SHIFTS
                .iter()
                .map(|&(x, y)| WorldPosition::new(base.x + x * 1024, base.y + y * 1024))
                .find(|&point| {
                    // A clipped ray needs retesting at its new sample spacing.
                    self.place_free(group, kind, point, &given)
                        && self.slot_reach(kind, goal_at, point) == point
                })
                .or_else(|| {
                    let free = |point| self.try_place(group, kind, point, &given);
                    let who = (player, kind, leader);
                    let mut place = grounds[0].next(self, shared, who, free);
                    if place.is_none() && kind != largest {
                        let own = grounds.iter().position(|ground| ground.serves(kind));
                        let own = own.unwrap_or_else(|| {
                            grounds.push(overflow::Overflow::new(kind, goal_at.tile_floor()));
                            grounds.len() - 1
                        });
                        place = grounds[own].next(self, shared, who, free);
                    }
                    self.group_work.overflow(u64::from(place.is_some()));
                    place
                });
            if let Some(place) = found {
                self.give_place(group, at, offset, place, Hold::Round(at), &mut given);
                continue;
            }
            // No room is left on the ground around the goal: a soldier on it
            // stays where it stands, and a comrade who was given that spot in
            // this round is served again. Nobody is moved off a spot where
            // somebody stays, so every soldier stays at most once.
            let stands = self.units[self.lookup[&group.members[at].id]]
                .state
                .position;
            let radius = kind.collision_radius();
            let tile = stands.tile_floor();
            let here = grounds.iter().any(|g| g.holds(shared, tile))
                && !tiles_around(tile)
                    .filter_map(|tile| given.get(&tile))
                    .flatten()
                    .any(|place| place.hold == Hold::Before && place.overlaps(stands, radius));
            if !here {
                // One who cannot walk to that ground heads for the goal, as
                // far as it gets.
                without_room.insert(at);
                self.give_place(group, at, offset, base, Hold::Stays, &mut given);
                continue;
            }
            for tile in tiles_around(tile) {
                let Some(places) = given.get_mut(&tile) else {
                    continue;
                };
                places.retain(|place| {
                    let Hold::Round(other) = place.hold else {
                        return true;
                    };
                    if !place.overlaps(stands, radius) {
                        return true;
                    }
                    let member = &group.members[other];
                    let kind = self.units[self.lookup[&member.id]].state.kind;
                    let desired = layout::oriented(goal_at, member.offset, group.heading);
                    let base = self.slot_reach(kind, goal_at, desired);
                    displaced.push_back((other, member.offset, kind, base));
                    false
                });
            }
            self.give_place(group, at, offset, stands, Hold::Stays, &mut given);
        }
        without_room
    }

    fn place_free(
        &self,
        group: &Group,
        kind: UnitKind,
        point: WorldPosition,
        given: &Given,
    ) -> bool {
        self.try_place(group, kind, point, given).is_ok()
    }

    /// Whether `point` is free, and if not, whether that holds for other
    /// armies of the player too.
    fn try_place(
        &self,
        group: &Group,
        kind: UnitKind,
        point: WorldPosition,
        given: &Given,
    ) -> Result<(), Refused> {
        let tile = point.tile_floor();
        let radius = kind.collision_radius();
        if self.static_clearance(kind, tile) == 0 || !self.body_position_clear(kind, point) {
            return Err(Refused::Everybody(None));
        }
        let apart = tiles_around(tile)
            .filter_map(|tile| given.get(&tile))
            .flatten()
            .all(|place| !place.overlaps(point, radius));
        if !apart {
            return Err(Refused::Here);
        }
        self.friend_on(group, kind, point).map_or(Ok(()), Err)
    }

    /// Whether somebody friendly from outside the group stands on `point`:
    /// armies sent to one place stand beside each other there.
    fn held_by_a_friend(&self, group: &Group, kind: UnitKind, point: WorldPosition) -> bool {
        self.friend_on(group, kind, point).is_some()
    }

    /// `held_by_a_friend`, with what it means to other armies.
    fn friend_on(&self, group: &Group, kind: UnitKind, point: WorldPosition) -> Option<Refused> {
        let player = self.units[self.lookup[&group.members[0].id]].state.player;
        let radius = kind.collision_radius();
        // An overfull tile counts as held without a look at who stands there.
        let mut refused = Refused::Here;
        let held = self.collisions.blocked(
            (point, radius + 512),
            kind.is_naval(),
            0,
            &self.group_work,
            |id| {
                let index = self.collisions.unit_index(id);
                let other = &self.units[index].state;
                let reach = i64::from(radius + other.kind.collision_radius());
                let holds = other.hp > 0
                    && !self.is_enemy(player, other.player)
                    && self.rests(id)
                    && path::squared(point, other.position) < reach * reach
                    && group.members.binary_search_by_key(&id, |m| m.id).is_err();
                if holds {
                    refused = Refused::Everybody(self.units[index].formation);
                }
                holds
            },
            |_| true,
        );
        held.then_some(refused)
    }

    /// Whether a soldier stands where it means to stay. One that fights, waits
    /// for its way or has not reached its own place yet moves on.
    fn rests(&self, id: EntityId) -> bool {
        let unit = &self.units[self.lookup[&id]];
        !unit.state.moving
            && unit.state.attack_target.is_none()
            && match unit
                .formation
                .and_then(|leader| self.formations.get(&leader))
            {
                Some(group) => group
                    .members
                    .binary_search_by_key(&id, |m| m.id)
                    .is_ok_and(|at| group.members[at].arrived),
                None => unit.order.is_none(),
            }
    }

    /// An army at its goal: a soldier whose place somebody else took since it
    /// set out gets another one. The others keep theirs. `shared` is what the
    /// armies before it in this pass found around their goals.
    pub(in crate::game_world::formation) fn renew_taken_places(
        &mut self,
        leader: EntityId,
        shared: &mut Grounds,
    ) {
        let Some(group) = self.formations.get(&leader) else {
            return;
        };
        let kind = |m: &Member| self.units[self.lookup[&m.id]].state.kind;
        let taken = group
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| !m.arrived && !m.detached && m.stalled < GIVE_UP_AFTER_TICKS)
            .filter(|(_, m)| self.held_by_a_friend(group, kind(m), m.goal))
            .map(|(at, m)| (at, m.offset))
            .collect::<Vec<_>>();
        if taken.is_empty() {
            return;
        }
        let mut given = Given::new();
        for (at, member) in group.members.iter().enumerate() {
            if taken.binary_search_by_key(&at, |t| t.0).is_err() {
                let place = Place {
                    at: member.goal,
                    radius: kind(member).collision_radius(),
                    hold: if member.arrived {
                        Hold::Stays
                    } else {
                        Hold::Before
                    },
                };
                given.entry(place.at.tile_floor()).or_default().push(place);
            }
        }
        let largest = group
            .members
            .iter()
            .map(kind)
            .max_by_key(|kind| kind.collision_radius())
            .unwrap_or(UnitKind::Militia);
        if let Some(mut group) = self.formations.remove(&leader) {
            let before: Vec<_> = taken
                .iter()
                .map(|t| (t.0, group.members[t.0].clone()))
                .collect();
            let without_room = self.give_places(&mut group, taken, largest, given, shared);
            // Without a better place it goes on waiting where it was: its
            // counters must run, so that it comes to rest.
            for (at, old) in before {
                let member = &group.members[at];
                let kind = self.units[self.lookup[&member.id]].state.kind;
                if without_room.contains(&at) || self.held_by_a_friend(&group, kind, member.goal) {
                    group.members[at] = old;
                }
            }
            self.formations.insert(leader, group);
        }
    }

    fn give_place(
        &self,
        group: &mut Group,
        at: usize,
        offset: WorldPosition,
        place: WorldPosition,
        hold: Hold,
        given: &mut Given,
    ) {
        let member = &mut group.members[at];
        let unit = self.units[self.lookup[&member.id]].state;
        member.offset = offset;
        member.goal = place;
        member.stalled = 0;
        member.remaining = i64::MAX;
        member.blocked = 0;
        member.start_offset = start_offset(group.travel_heading, group.anchor, unit.position);
        member.carry = 0;
        member.arrived = false;
        member.detached = false;
        member.following_corridor = false;
        given.entry(place.tile_floor()).or_default().push(Place {
            at: place,
            radius: unit.kind.collision_radius(),
            hold,
        });
    }
}

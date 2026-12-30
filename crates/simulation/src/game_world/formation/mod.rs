//! The first member carries the group's scheduler state, never a second unit.
//! Its physical position stays independent of the shared centroid anchor.
use super::orders::diagnostics::near_goal;
use super::*;
use aoe_core::{Formation, MAX_FORMATION_MEMBERS, MAX_MOVE_DESTINATIONS};

mod anchor;
#[path = "orders/breach.rs"]
mod breach;
mod combat;
mod detach;
#[path = "orders/detour.rs"]
mod detour;
mod hash;
pub(super) mod layout;
mod orders;
#[path = "orders/prepare.rs"]
mod prepare;
pub use prepare::{FormationMoveRequest, PreparedFormationMove};
use prepare::{Leg, Prepared};
mod packing;
mod path;
mod resume;
mod selection;
pub use selection::GroupProbe;
mod slots;
mod steering;
pub(crate) use anchor::AnchorPace;
pub(super) use combat::look_chunks;
pub(crate) use path::step as group_step;
pub(crate) use resume::Resume;
pub(crate) use steering::{Formations, RideRefusals, Rides};

const FRACTION: u64 = 1 << 32;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Motion {
    pub(crate) target: WorldPosition,
    pub(crate) center: WorldPosition,
    pub(crate) goal: WorldPosition,
    pub(crate) budget: i32,
    pub(crate) carry: u64,
    pub(crate) navigating: bool,
    pub(crate) final_leg: bool,
    pub(crate) done: bool,
    pub(crate) facing: Facing,
    pub(crate) obstructed: bool,
    pub(crate) path_progress: i64,
    pub(crate) neighbor_radius: i32,
    pub(crate) certified: bool,
    /// No person sees the member and it is not fighting: it steps as part of
    /// its company's body, through other bodies, only terrain and buildings
    /// stopping it (`GameWorld::unseen_bystander`).
    pub(crate) unseen: bool,
    pub(crate) static_clear: bool,
    pub(crate) remaining: i64,
    pub(crate) near_center: bool,
}

impl Motion {
    /// Pure member bookkeeping belongs to the parallel proposal. An ordered
    /// collision adjustment rebuilds it from the final position.
    pub(crate) fn at(mut self, position: WorldPosition) -> Self {
        self.remaining = path::distance(position, self.goal);
        self.near_center = path::squared(position, self.center) <= 512_i64.pow(2);
        self
    }
}

/// A member trailing its slot catches up at up to 1.5 times the group pace,
/// capped by its own speed. Faster roles placed far from their start (scouts
/// ahead, rams behind) re-form within the march instead of after it.
pub(crate) fn matched_speed(pace: (u64, u64), own: (u64, u64)) -> u64 {
    let catch_up = u128::from(pace.0) * u128::from(FRACTION) * 3 / (u128::from(pace.1) * 2);
    let cap = u128::from(own.0) * u128::from(FRACTION) / u128::from(own.1);
    catch_up.min(cap) as u64
}

#[derive(Clone, Debug)]
pub(crate) struct Member {
    id: EntityId,
    offset: WorldPosition,
    start_offset: WorldPosition,
    goal: WorldPosition,
    target: WorldPosition,
    center: WorldPosition,
    ideal: WorldPosition,
    target_progress: i64,
    carry: u64,
    rank: usize,
    cursor: usize,
    progress: i64,
    blocked: u16,
    detour_progress: i64,
    arrived: bool,
    detached: bool,
    following_corridor: bool,
    /// Ticks since the anchor arrived that this member neither reached its
    /// slot nor reduced its distance by half a tile. At `GIVE_UP_AFTER_TICKS` it stops where it stands, so
    /// one boxed-in unit cannot keep the whole group unsettled.
    stalled: u16,
    remaining: i64,
    /// Its own search found no way: until this tick, ground that holds it is
    /// no reason to ask again at once.
    no_way_until: u64,
}

impl Member {
    /// A member standing at `stands` and aiming at `goal`, before its slot is
    /// laid out. While the army waits for its road he stays where he is.
    fn new(id: EntityId, stands: WorldPosition, goal: WorldPosition) -> Self {
        Self {
            id,
            offset: WorldPosition::new(0, 0),
            start_offset: WorldPosition::new(0, 0),
            goal,
            target: stands,
            center: stands,
            ideal: stands,
            target_progress: 0,
            carry: 0,
            rank: 0,
            cursor: 0,
            progress: 0,
            blocked: 0,
            detour_progress: 0,
            arrived: false,
            detached: false,
            following_corridor: false,
            stalled: 0,
            remaining: i64::MAX,
            no_way_until: 0,
        }
    }
}

/// What a room sample depends on: sample cell, rear cells, route end, route
/// points, half width.
type RoomKey = (i64, i64, i64, usize, i32);

#[derive(Debug)]
pub(crate) struct Group {
    form: Formation,
    members: Vec<Member>,
    anchor: WorldPosition,
    /// Stable order orientation; tile refinement must not rotate the whole army.
    heading: WorldPosition,
    /// Current anchor path leg; the destination's orientation stays fixed.
    travel_heading: WorldPosition,
    facing: Facing,
    speed: (u64, u64),
    pace: (u64, u64),
    /// Optional order-owned pace for coordinating independent selections.
    speed_limit: Option<(u64, u64)>,
    settled: bool,
    direct: bool,
    gap: i32,
    packing_files: usize,
    /// The route's room as last sampled, with the key it was sampled under.
    /// Derived, never hashed or saved; see `steering/room.rs`.
    room_cache: Option<(RoomKey, i32)>,
    /// Long files retain their spacing across later clearance/rank changes.
    long_files: bool,
    /// How far the column of a narrow place lies behind the middle of the
    /// army, so that its head goes on and the others fall in after it.
    column_back: i32,
    form_start: i64,
    form_distance: i64,
    half_width: i32,
    /// Rebuilt during target preparation, never retained as canonical state.
    static_area: Option<super::movement_step::certificates::StaticArea>,
    destination: WorldPosition,
    queue: VecDeque<MovementWaypoint>,
    marker: MovementWaypoint,
    attack_move: bool,
    /// Finish the interrupted route and its queued waypoints after a building attack.
    continuing_after_building: bool,
    /// The hostile obstacle this leg is approaching on the way to the marker.
    breach: Option<EntityId>,
    path: path::Path,
    /// Route end when the anchor corridor was last straightened.
    taut_end: Option<WorldPosition>,
    progress: i64,
    path_cursor: usize,
    /// A riding group whose placement was refused steers until this tick
    /// (`group_ride::place_riding_groups`) instead of riding again at once.
    rides_from: u64,
    /// After a refused march this order steers locally until this tick.
    /// A replacement order or a different group has its own clock.
    column_from: u64,
    pub(in crate::game_world::formation) column_since: Option<u64>,
    pub(in crate::game_world::formation) tactical_leg: bool,
    /// Once the column must detour, ask for the next leg to its actual
    /// goal instead of inching back towards the obstacle between legs.
    pub(in crate::game_world::formation) follow_corridor: bool,
    /// A scout ended where the ground goes no further, although it lay nearer
    /// the goal: only the whole road leads on. Scouting again would bring the
    /// army back to the same place for ever.
    pub(in crate::game_world::formation) whole_road: bool,
    /// An attack-move group last refused a ride for an enemy: it rides again
    /// only ten tiles past contact (`steering::contact`).
    in_contact: bool,
}

impl Group {
    pub(super) fn limited_speed(&self, own: (u64, u64)) -> (u64, u64) {
        self.speed_limit
            .filter(|pace| {
                u128::from(pace.0) * u128::from(own.1) < u128::from(own.0) * u128::from(pace.1)
            })
            .unwrap_or(own)
    }

    pub(super) fn static_covers(&self, at: WorldPosition, kind: UnitKind) -> bool {
        self.static_area
            .is_some_and(|area| area.covers(at, kind.collision_radius(), 513))
    }
}

impl GameWorld {
    pub(crate) fn formation_movement_goal(
        &self,
        id: EntityId,
        leader: EntityId,
    ) -> Option<WorldPosition> {
        self.formations
            .with_movement_goal(leader)
            .filter(|g| {
                g.members
                    .binary_search_by_key(&id, |m| m.id)
                    .is_ok_and(|at| !g.members[at].arrived)
            })
            .map(|g| g.destination)
    }

    #[cfg(test)]
    pub(crate) fn formation_matches(
        &self,
        ids: &[EntityId],
        goal: WorldPosition,
        attack_move: bool,
    ) -> bool {
        let Some(leader) = ids
            .first()
            .and_then(|id| self.lookup.get(id))
            .and_then(|&index| self.units[index].formation)
        else {
            return false;
        };
        self.formations.get(&leader).is_some_and(|group| {
            group.attack_move == attack_move
                && (if group.breach.is_some() {
                    group.marker.position == goal
                } else if attack_move {
                    group.destination == goal
                } else {
                    near_goal(group.destination, goal)
                })
                && group.members.iter().map(|m| m.id).eq(ids.iter().copied())
        })
    }

    pub fn formation(&self, id: EntityId) -> Option<Formation> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        Some(self.formations.get(&leader)?.form)
    }

    /// Files the block marches in now and its member count; fewer files than
    /// members means the block has narrowed for a passage.
    #[cfg(test)]
    pub(crate) fn formation_files(&self, id: EntityId) -> Option<(usize, usize)> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        let group = self.formations.get(&leader)?;
        Some((group.packing_files, group.members.len()))
    }

    pub fn formation_anchor(&self, id: EntityId) -> Option<WorldPosition> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        Some(self.formations.get(&leader)?.anchor)
    }

    pub fn formation_slot(&self, id: EntityId) -> Option<WorldPosition> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        let group = self.formations.get(&leader)?;
        let member = group.members.iter().find(|m| m.id == id)?;
        Some(if group.anchor == group.destination {
            member.goal
        } else {
            let block = layout::Rotation::new(group.heading);
            steering::road::Frame::new(group, block).place(
                &group.path,
                member.offset,
                member.cursor,
            )
        })
    }

    /// Where the member's slot lies once the group has reached its destination.
    pub fn formation_destination_slot(&self, id: EntityId) -> Option<WorldPosition> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        self.member_goal_for_leader(id, leader)
    }

    fn member_goal_for_leader(&self, id: EntityId, leader: EntityId) -> Option<WorldPosition> {
        let group = self.formations.get(&leader)?;
        Some(group.members[group.member_index(id)?].goal)
    }

    /// The stage observer visits every unit every tick. Read the order and
    /// formation from its storage slot instead of looking it up twice by id.
    pub fn unit_destinations(
        &self,
        realm: Option<PlayerId>,
    ) -> impl Iterator<Item = (&GameUnit, Option<WorldPosition>, Option<WorldPosition>)> {
        self.units.iter().map(move |stored| {
            let unit = &stored.state;
            if unit.hp == 0 || realm.is_some_and(|id| id != unit.player) {
                return (unit, None, None);
            }
            let order = stored.order.as_ref().map(|order| order.destination);
            let slot = stored
                .formation
                .and_then(|leader| self.member_goal_for_leader(unit.id, leader));
            (unit, order, slot)
        })
    }

    /// The members of `leader`'s group still in it.
    pub(crate) fn attached_members(&self, leader: EntityId) -> Vec<EntityId> {
        self.formations.get(&leader).map_or_else(Vec::new, |group| {
            group
                .members
                .iter()
                .filter(|m| !m.detached)
                .map(|m| m.id)
                .collect()
        })
    }

    pub(crate) fn leave_group(&mut self, id: EntityId) {
        self.leave_groups(&[id]);
    }

    /// Several units leave their groups at once, for example the subset that a
    /// new order takes. Each affected group is rebuilt once; an emptied group
    /// is deleted. Every leaver stops where it stands.
    pub(crate) fn leave_groups(&mut self, ids: &[EntityId]) {
        let mut leaving = BTreeMap::<EntityId, Vec<EntityId>>::new();
        for &id in ids {
            if let Some(leader) = self.lookup.get(&id).and_then(|&i| self.units[i].formation) {
                leaving.entry(leader).or_default().push(id);
            }
        }
        let mut stopped = Vec::new();
        for (leader, mut leavers) in leaving {
            leavers.sort_unstable();
            self.wake_parked_formation(leader);
            if let Some(mut group) = self.formations.remove(&leader) {
                group
                    .members
                    .retain(|m| leavers.binary_search(&m.id).is_err());
                // Members stay in id order, so the first is the new carrier.
                if let Some(at) = group
                    .members
                    .iter()
                    .position(|member| !member.detached)
                    .or_else(|| (!group.members.is_empty()).then_some(0))
                {
                    let carrier = group.members[at].id;
                    group.forget_departures();
                    group.members[at].detached = false;
                    self.economy.note_group_rewrite(group.members.len());
                    if carrier != leader {
                        self.hand_over_route(leader, carrier);
                        for member in &group.members {
                            if let Some(&index) = self.lookup.get(&member.id) {
                                self.units[index].formation = Some(carrier);
                            }
                        }
                    }
                    self.formations.insert(carrier, group);
                }
            }
            stopped.extend(leavers);
        }
        for id in stopped {
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].formation = None;
                self.stop_member(index);
            }
        }
    }

    /// The group's scheduler state lives on its first member. When that unit
    /// leaves, the next one takes over the route, its planner and its flags.
    fn hand_over_route(&mut self, from: EntityId, to: EntityId) {
        let (from, at) = (self.lookup[&from], self.lookup[&to]);
        let planner = self.take_planner(from);
        let old = &mut self.units[from];
        let (order, route) = (old.order.take(), std::mem::take(&mut old.route));
        let (planning, since, fast) =
            (old.state.planning, old.planning_since, old.fast_route_tried);
        let issuer = old.route_issuer.take();
        let caller = old.route_caller.take();
        let kind = old.route_work_kind;
        let lookahead = old.lookahead_work.take();
        self.discard_route_lookahead(at);
        self.store_planner(at, planner);
        let new = &mut self.units[at];
        new.order = order;
        new.route_issuer = issuer;
        new.route_caller = caller;
        new.route_work_kind = kind;
        new.lookahead_work = lookahead;
        new.route = route;
        new.state.planning = planning;
        new.planning_since = since;
        new.fast_route_tried = fast;
        if order.is_some() {
            self.active_movers.insert(to);
        }
    }

    /// Whether the unit's group is still on its way.
    pub(in crate::game_world) fn in_marching_group(&self, id: EntityId) -> bool {
        self.units[self.lookup[&id]]
            .formation
            .and_then(|leader| self.formations.get(&leader))
            .is_some_and(|group| !group.settled)
    }

    /// Deletes the group led by `leader` and returns its members' ids. Nothing
    /// steers them afterwards; the caller stops each one.
    pub(crate) fn dissolve_group(&mut self, leader: EntityId) -> Vec<EntityId> {
        self.formations
            .remove(&leader)
            .map(|group| group.members.iter().map(|member| member.id).collect())
            .unwrap_or_default()
    }

    /// Released members stop through ordinary movement and queue handling.
    pub(crate) fn stop_member(&mut self, index: usize) {
        let id = self.units[index].state.id;
        self.combat.quiet.leave_patrol(id);
        self.stop_movement(index);
        self.discard_move_queue_for_order(id);
        self.units[index].state.task = UnitTask::Idle;
        self.active_movers.remove(id);
    }

    pub(crate) fn formation_waypoints(&self, id: EntityId) -> Option<Vec<MovementWaypoint>> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        let group = self.formations.get(&leader)?;
        Some(if group.settled {
            Vec::new()
        } else {
            std::iter::once(group.marker)
                .chain(group.queue.iter().copied())
                .collect()
        })
    }

    pub(crate) fn set_formation_marker(&mut self, id: EntityId, marker: MovementWaypoint) {
        if let Some(leader) = self.lookup.get(&id).and_then(|&i| self.units[i].formation)
            && let Some(group) = self.formations.get_mut(&leader)
        {
            group.marker = marker;
        }
    }

    pub(crate) fn continue_formation_after_building(&mut self, id: EntityId) {
        if let Some(leader) = self.lookup.get(&id).and_then(|&i| self.units[i].formation)
            && let Some(group) = self.formations.get_mut(&leader)
        {
            group.continuing_after_building = true;
        }
    }

    /// The command endpoint and pending leg count, even after settling.
    pub(crate) fn formation_queue_summary(&self, id: EntityId) -> Option<(WorldPosition, usize)> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        let group = self.formations.get(&leader)?;
        Some((group.destination, group.queue.len()))
    }
}

#[cfg(test)]
mod tests;

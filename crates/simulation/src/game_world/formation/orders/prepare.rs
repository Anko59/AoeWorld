//! The read-only half of a group move order. A worker decides it against the
//! world as the tick found it; the tick thread applies it in order.
use super::*;

/// The surviving selection, its centroid and destination validation.
#[derive(Debug)]
pub(super) struct Prepared {
    pub(super) named: usize,
    pub(super) ids: Vec<EntityId>,
    pub(super) centroid: WorldPosition,
    pub(super) destination: Result<WorldPosition, EconomyError>,
}

/// The first leg of an army: its origin, the stop before any breach, and the
/// group. Its marker, path and speed wait for the route.
#[derive(Debug)]
pub(super) struct Leg {
    pub(super) origin: WorldPosition,
    pub(super) requested_destination: WorldPosition,
    pub(super) destination: WorldPosition,
    pub(super) breach: Option<EntityId>,
    pub(super) group: Group,
}

/// A group move order decided on a worker, or its refusal.
#[derive(Debug)]
pub struct PreparedFormationMove {
    pub(super) selection: Result<Prepared, EconomyError>,
    /// None when no new march is needed as the world stands: a queued order
    /// may only append to a running group, a repeated one changes nothing.
    pub(super) leg: Option<Result<Leg, EconomyError>>,
}

/// A group move order to decide ahead of the tick's apply loop.
#[derive(Clone, Copy, Debug)]
pub struct FormationMoveRequest<'a> {
    pub player: PlayerId,
    pub ids: &'a [EntityId],
    pub form: Formation,
    pub destination: WorldPosition,
    pub queued: bool,
    pub attack_move: bool,
}

impl GameWorld {
    /// Decide a tick's group move orders side by side on the workers, each
    /// against the world as it stands. Slot `n` answers request `n`.
    pub fn prepare_formation_moves(
        &self,
        requests: &[Option<FormationMoveRequest<'_>>],
    ) -> Vec<Option<PreparedFormationMove>> {
        // Keep empty slots in order, but don't send each one to a helper.
        crate::game_world::parallel::par_map_each(requests, |request| {
            self.prepare_formation_move((*request)?)
        })
    }

    /// Command rosters and trebuchet packing can change during ordered apply.
    fn prepare_formation_move(
        &self,
        request: FormationMoveRequest<'_>,
    ) -> Option<PreparedFormationMove> {
        let FormationMoveRequest {
            player,
            ids,
            form,
            destination,
            queued,
            attack_move,
        } = request;
        // A held man is placed by the order itself, so it is planned then.
        if ids.iter().any(|id| {
            self.is_held(*id)
                || self.economy.captains.armies.contains_key(id)
                || self.economy.generals.commands.contains_key(id)
                || (attack_move && self.captain_controller(*id).is_some())
                || self.unit(*id).is_some_and(|unit| {
                    matches!(unit.kind, UnitKind::Trebuchet | UnitKind::TrebuchetUnpacked)
                })
        }) {
            return None;
        }
        let selection = self.plan_formation_move(player, ids, destination, attack_move);
        let leg = match &selection {
            Ok(Prepared {
                ids,
                centroid,
                destination: Ok(destination),
                ..
            }) if !queued
                && !self.follows_already(ids, form, *destination, attack_move)
                && !(self.army_objective(player, *destination)
                    && ids
                        .iter()
                        .any(|&id| self.on_objective(id, form, attack_move, *destination))) =>
            {
                Some(
                    self.plan_formation_leg(
                        player,
                        ids,
                        *centroid,
                        *destination,
                        form,
                        attack_move,
                    )
                    .map(|mut leg| {
                        self.layout_formation_leg(ids, &mut leg.group);
                        leg
                    }),
                )
            }
            _ => None,
        };
        Some(PreparedFormationMove { selection, leg })
    }

    /// The same order again, for an army still on its way.
    pub(super) fn follows_already(
        &self,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        attack_move: bool,
    ) -> bool {
        let leader = self.units[self.lookup[&ids[0]]].formation.unwrap_or(ids[0]);
        self.formations.get(&leader).is_some_and(|group| {
            !group.settled
                && group.form == form
                && group.attack_move == attack_move
                // Combat firing points are contacts: a nearby one may enter range.
                && if attack_move {
                    group.marker.position == destination
                } else {
                    near_goal(group.destination, destination)
                }
                && group.members.iter().map(|m| m.id).eq(ids.iter().copied())
        })
    }

    pub(super) fn plan_formation_move(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        destination: WorldPosition,
        attack_move: bool,
    ) -> Result<Prepared, EconomyError> {
        let named = ids.len();
        let (ids, centroid) = self.formation_members(player, ids)?;
        let destination = if self.config.valid_map_position(destination) {
            let saved = self
                .saved_route_for(ids[0], true)
                .and_then(|route| route.formation_marker);
            let returning = self.formations.returning;
            let destination = if [saved, returning].contains(&Some(destination)) {
                destination
            } else {
                self.config.snap_ground_position(destination)
            };
            let point = if attack_move {
                self.muster_destination(player, &ids, centroid, destination)
            } else {
                Ok(destination)
            };
            point.and_then(|at| {
                self.validate_formation_destination(player, at, attack_move)
                    .map(|()| at)
            })
        } else {
            Err(GameWorldError::InvalidPosition.into())
        };
        Ok(Prepared {
            named,
            ids,
            centroid,
            destination,
        })
    }

    pub(super) fn plan_formation_leg(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        centroid: WorldPosition,
        requested_destination: WorldPosition,
        form: Formation,
        attack_move: bool,
    ) -> Result<Leg, EconomyError> {
        let saved = self
            .saved_route_for(ids[0], true)
            .filter(|route| route.formation_marker == Some(requested_destination));
        let origin = if let Some(route) = saved {
            route.origin
        } else {
            self.formation_origin(ids, centroid)?
        };
        let (destination, breach) =
            if saved.is_some_and(|route| route.destination == requested_destination) {
                (requested_destination, None)
            } else {
                self.formation_leg(
                    player,
                    origin,
                    requested_destination,
                    form,
                    ids,
                    attack_move,
                )?
            };
        let heading = WorldPosition::new(destination.x - origin.x, destination.y - origin.y);
        let heading = if heading == WorldPosition::new(0, 0) {
            WorldPosition::new(1024, 0)
        } else {
            heading
        };
        let facing = facing_for(i64::from(heading.x), i64::from(heading.y), Facing::South);
        let members = ids
            .iter()
            .copied()
            .map(|id| {
                let stands = self.units[self.lookup[&id]].state.position;
                Member::new(id, stands, destination)
            })
            .collect();
        let group = Group {
            column_since: None,
            tactical_leg: false,
            follow_corridor: false,
            whole_road: self.knows_whole_road(ids, destination),
            form,
            members,
            anchor: origin,
            heading,
            travel_heading: heading,
            facing,
            speed: (0, 1),
            pace: (0, 1),
            speed_limit: None,
            settled: false,
            direct: false,
            gap: 0,
            packing_files: ids.len(),
            room_cache: None,
            long_files: false,
            column_back: 0,
            form_start: 0,
            form_distance: 0,
            half_width: 0,
            static_area: None,
            destination,
            queue: VecDeque::new(),
            marker: MovementWaypoint {
                position: destination,
                attack_move,
                order_id: 0,
            },
            attack_move,
            continuing_after_building: false,
            rides_from: 0,
            column_from: 0,
            in_contact: false,
            breach,
            path: path::Path::default(),
            taut_end: None,
            progress: 0,
            path_cursor: 0,
        };
        Ok(Leg {
            origin,
            requested_destination,
            destination,
            breach,
            group,
        })
    }

    /// The same order again, or small armies of one goal made into one: what
    /// they learned about the way there still holds.
    fn knows_whole_road(&self, ids: &[EntityId], destination: WorldPosition) -> bool {
        const SAME_GOAL: i64 = 8 * 1024;
        ids.iter().any(|id| {
            self.lookup
                .get(id)
                .and_then(|&index| self.formations.get(&self.units[index].formation?))
                .is_some_and(|group| {
                    group.whole_road && path::distance(group.destination, destination) <= SAME_GOAL
                })
        })
    }

    /// The carrier of an army that met a dead end on the way to its goal.
    pub(crate) fn takes_whole_road(&self, carrier: EntityId) -> bool {
        self.formations
            .get(&carrier)
            .is_some_and(|group| group.whole_road)
    }

    pub(super) fn layout_formation_leg(&self, ids: &[EntityId], group: &mut Group) {
        group.gap = self.block_gap(group.form, ids);
        self.layout_group_slots(group);
        group.direct = self.direct_order(group.anchor, group.destination, group);
    }
}

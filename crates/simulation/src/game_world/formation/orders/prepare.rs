//! The read-only half of a group move order. A worker decides it against the
//! world as the tick found it; the tick thread applies it in order.
use super::*;

/// What `plan_formation_move` decided: who moves, where, and the army laid out.
#[derive(Debug)]
pub(super) struct Prepared {
    pub(super) named: usize,
    pub(super) ids: Vec<EntityId>,
    pub(super) centroid: WorldPosition,
    pub(super) destination: WorldPosition,
    /// Absent for a queued order, which may only append to a running group.
    pub(super) leg: Option<Result<Leg, EconomyError>>,
}

/// The first leg of an army: its origin, the stop before any breach, and the
/// group with its slots assigned. Marker, path and speed wait for the route.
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
pub struct PreparedFormationMove(pub(super) Result<Prepared, EconomyError>);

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
        crate::game_world::parallel::par_map_each(requests, |request| {
            let r = (*request)?;
            self.prepare_formation_move(
                r.player,
                r.ids,
                r.form,
                r.destination,
                r.queued,
                r.attack_move,
            )
        })
    }

    /// The decision of `issue_player_formation_move` for a selection of
    /// ordinary soldiers; `None` when an army's General is selected, which the
    /// tick thread resolves on its own.
    pub fn prepare_formation_move(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
    ) -> Option<PreparedFormationMove> {
        if ids
            .iter()
            .any(|id| self.economy.generals.armies.contains_key(id))
        {
            return None;
        }
        Some(PreparedFormationMove(self.plan_formation_move(
            player,
            ids,
            form,
            destination,
            queued,
            attack_move,
        )))
    }

    pub(super) fn plan_formation_move(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
        destination: WorldPosition,
        queued: bool,
        attack_move: bool,
    ) -> Result<Prepared, EconomyError> {
        let named = ids.len();
        let (ids, centroid) = self.formation_members(player, ids)?;
        if !self.config.valid_map_position(destination) {
            return Err(GameWorldError::InvalidPosition.into());
        }
        let destination = self.config.snap_ground_position(destination);
        self.validate_formation_destination(player, destination, attack_move)?;
        let leg = (!queued).then(|| {
            self.plan_formation_leg(player, &ids, centroid, destination, form, attack_move)
        });
        Ok(Prepared {
            named,
            ids,
            centroid,
            destination,
            leg,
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
        let origin = self.formation_origin(ids, centroid)?;
        let (destination, breach) = self.formation_leg(
            player,
            origin,
            requested_destination,
            form,
            ids,
            attack_move,
        )?;
        let heading = WorldPosition::new(destination.x - origin.x, destination.y - origin.y);
        let heading = if heading == WorldPosition::new(0, 0) {
            WorldPosition::new(1024, 0)
        } else {
            heading
        };
        let facing = facing_for(i64::from(heading.x), i64::from(heading.y), Facing::South);
        let (gap, narrow_gap) = self.formation_gaps(ids);
        let members = ids
            .iter()
            .copied()
            .map(|id| Member {
                id,
                offset: WorldPosition::new(0, 0),
                start_offset: WorldPosition::new(0, 0),
                goal: destination,
                target: origin,
                center: origin,
                ideal: origin,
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
                retries: 0,
                remaining: i64::MAX,
            })
            .collect();
        let mut group = Group {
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
            gap,
            narrow_gap,
            slots_tight: false,
            packing_files: ids.len(),
            long_files: false,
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
            breach,
            path: path::Path::new(std::iter::once(origin), self.group_work.clone()),
            taut_end: None,
            progress: 0,
            path_cursor: 0,
        };
        group.speed = self.group_speed(&group).0;
        group.pace = group.speed;
        self.assign_group_slots(&mut group);
        group.direct = self.direct_order(origin, destination, &group);
        Ok(Leg {
            origin,
            requested_destination,
            destination,
            breach,
            group,
        })
    }
}

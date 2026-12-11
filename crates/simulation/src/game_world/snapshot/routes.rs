//! Committed waypoints survive a save. Searches can start again at their end.
use super::GameWorld;
use crate::game_world::{StoredUnit, route_scheduler::RouteWorkKind};
use aoe_core::{EntityId, WorldConfig, WorldPosition};
use aoe_map::RegionChunk;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const ABSOLUTE: u8 = RegionChunk::STEP_OFFSETS.len() as u8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoutePoints {
    steps: Vec<u8>,
    absolute: Vec<WorldPosition>,
}

impl RoutePoints {
    pub(crate) fn pack(
        mut from: WorldPosition,
        points: impl IntoIterator<Item = WorldPosition>,
    ) -> Self {
        let mut steps = Vec::new();
        let mut absolute = Vec::new();
        for to in points {
            let dx = to.x - from.x;
            let dy = to.y - from.y;
            let step = RegionChunk::STEP_OFFSETS
                .iter()
                .position(|&(x, y)| (x * 1024, y * 1024) == (dx, dy));
            steps.push(step.map_or_else(
                || {
                    absolute.push(to);
                    ABSOLUTE
                },
                |step| step as u8,
            ));
            from = to;
        }
        Self { steps, absolute }
    }

    pub(crate) fn unpack(
        &self,
        config: WorldConfig,
        mut from: WorldPosition,
    ) -> Option<VecDeque<WorldPosition>> {
        let mut absolute = self.absolute.iter().copied();
        let mut points = VecDeque::with_capacity(self.steps.len());
        for &step in &self.steps {
            let to = if step == ABSOLUTE {
                absolute.next()?
            } else {
                let &(dx, dy) = RegionChunk::STEP_OFFSETS.get(usize::from(step))?;
                WorldPosition::new(
                    from.x.checked_add(dx * 1024)?,
                    from.y.checked_add(dy * 1024)?,
                )
            };
            if !config.valid_map_position(to) {
                return None;
            }
            points.push_back(to);
            from = to;
        }
        absolute.next().is_none().then_some(points)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedRoute {
    pub(crate) origin: WorldPosition,
    pub(crate) destination: WorldPosition,
    points: RoutePoints,
}

impl SavedRoute {
    pub(crate) fn new(unit: &StoredUnit, origin: WorldPosition) -> Option<Self> {
        let order = unit.order?;
        // A unit searching its next leg still walks the legs it committed:
        // they are saved, and its next search starts at their end (#1849).
        (!unit.state.planning || !unit.route.is_empty()).then(|| Self {
            origin,
            destination: order.destination,
            points: RoutePoints::pack(
                origin,
                std::iter::once(order.waypoint).chain(unit.route.iter().copied()),
            ),
        })
    }

    /// The route of a group standing at its destination: one point, no search.
    pub(crate) fn arrived(at: WorldPosition) -> Self {
        Self {
            origin: at,
            destination: at,
            points: RoutePoints::pack(at, std::iter::once(at)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedFormationRoute {
    pub(crate) ahead: SavedRoute,
    pub(crate) behind: Option<(WorldPosition, RoutePoints)>,
    pub(crate) direct: bool,
}

/// One decoded route available during the synchronous reissue of its job.
#[derive(Debug)]
pub(crate) struct RestoringRoute {
    id: EntityId,
    pub(crate) origin: WorldPosition,
    pub(crate) destination: WorldPosition,
    waypoint: WorldPosition,
    remaining: VecDeque<WorldPosition>,
    pub(crate) formation_marker: Option<WorldPosition>,
}

impl GameWorld {
    pub(crate) fn use_saved_route(
        &mut self,
        id: EntityId,
        route: Option<&SavedRoute>,
        formation_marker: Option<WorldPosition>,
    ) -> bool {
        self.saved_route = route.and_then(|route| {
            if !self.config.valid_map_position(route.origin)
                || !self.config.valid_map_position(route.destination)
            {
                return None;
            }
            let mut remaining = route.points.unpack(self.config, route.origin)?;
            let waypoint = remaining.pop_front()?;
            Some(RestoringRoute {
                id,
                origin: route.origin,
                destination: route.destination,
                waypoint,
                remaining,
                formation_marker,
            })
        });
        self.saved_route.is_some()
    }

    pub(crate) fn saved_route_for(&self, id: EntityId, group: bool) -> Option<&RestoringRoute> {
        let route = self.saved_route.as_ref()?;
        (route.id == id && route.formation_marker.is_some() == group).then_some(route)
    }

    pub(crate) fn take_saved_waypoints(
        &mut self,
        id: EntityId,
        origin: WorldPosition,
        destination: WorldPosition,
    ) -> Option<(WorldPosition, VecDeque<WorldPosition>)> {
        let route = self.saved_route.as_ref()?;
        if route.id != id || route.origin != origin || route.destination != destination {
            return None;
        }
        let route = self.saved_route.take()?;
        Some((route.waypoint, route.remaining))
    }

    /// Once the committed segment ends, any new search is ordinary route work.
    pub(crate) fn finish_saved_route(&mut self, id: EntityId, supplied: bool) -> bool {
        let used = self.saved_route.take().is_none() && supplied;
        if used && let Some(&index) = self.lookup.get(&id) {
            self.units.unreported(index).route_work_kind = RouteWorkKind::Other;
        }
        used
    }
}

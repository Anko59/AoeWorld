//! An attack-move member that fought leaves its group. When its last target
//! is gone and nothing else is in reach, it marches on to its slot again.
use super::*;
mod regroup;
use crate::game_world::combat::targeting::Look;
use crate::game_world::snapshot::{FormationRecord, RoutePoints, SavedFormationRoute, SavedRoute};

/// How many empty looks, four ticks apart, end a fight for good.
const EMPTY_LOOKS: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Resume {
    pub(crate) slot: WorldPosition,
    pub(crate) marker: MovementWaypoint,
    pub(crate) empty: u8,
    pub(crate) after_building: bool,
    /// The shape its army marched in.
    pub(crate) form: Formation,
}

impl Resume {
    pub(crate) fn new(slot: WorldPosition, marker: MovementWaypoint) -> Self {
        Self {
            slot,
            marker,
            empty: 0,
            after_building: false,
            form: Formation::Line,
        }
    }
}

impl GameWorld {
    /// Keep a coordinated march together when a file enters a detailed view.
    pub(crate) fn file_pace(&self, id: EntityId) -> Option<(u64, u64)> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        self.formations.get(&leader)?.speed_limit
    }

    /// The shared FIFO precedes any waypoints later appended to this member.
    pub(crate) fn detached_waypoints(&self, id: EntityId) -> PlayerMoveQueue {
        let group = self.units[self.lookup[&id]]
            .formation
            .and_then(|leader| self.formations.get(&leader));
        let mut queue = PlayerMoveQueue::default();
        queue.pending.extend(
            group
                .into_iter()
                .flat_map(|group| group.queue.iter())
                .copied(),
        );
        if let Some(personal) = self.move_queues.get(&id) {
            queue.pending.extend(personal.pending.iter().copied());
            queue.continuing_after_building = personal.continuing_after_building;
        }
        queue
    }

    /// Current attack-move destination while fighting or looking for another target.
    pub(crate) fn offensive_resume(&self, id: EntityId) -> Option<Resume> {
        self.combat
            .attackers
            .get(&id)
            .and_then(|attacker| attacker.resume)
            .or_else(|| self.combat.resuming.get(&id).copied())
    }

    pub(super) fn advance_resumes(&mut self, changed: &mut Vec<EntityId>) {
        if self.combat.resuming.is_empty() {
            return;
        }
        let ids = self.combat.resuming.keys().copied().collect::<Vec<_>>();
        let mut due = Vec::new();
        let mut parties = BTreeMap::<_, Vec<usize>>::new();
        let mut alone = Vec::new();
        for id in ids {
            let Some(resume) = self.combat.resuming.get(&id).copied() else {
                continue;
            };
            let idle = self.unit(id).filter(|u| {
                u.hp > 0
                    && !u.moving
                    && !u.planning
                    && matches!(u.task, UnitTask::Idle)
                    && !self.combat.attackers.contains_key(&id)
                    && !self.embarked(id)
            });
            // A new order, a death or a fresh fight ends the wait.
            let Some(unit) = idle else {
                self.combat.resuming.remove(&id);
                continue;
            };
            let at = unit.position.tile_floor();
            let distant = !self.vision.human_seats.is_empty()
                && !self.vision.human_seats.contains(&unit.player)
                && !self.watched_tile(at)
                && !unit.kind.is_naval()
                && !unit.auto_scout
                && unit.stance == aoe_core::CombatStance::Aggressive
                && crate::game_world::combat::office::plain_weapon(unit.kind);
            let phase = if distant {
                u64::from(unit.player.0)
            } else {
                u64::from(id.0)
            };
            if !(self.tick.0 + phase).is_multiple_of(self.config.ticks(4)) {
                continue;
            }
            let place = due.len();
            due.push((id, unit.position, resume));
            if distant {
                let key = (
                    unit.player,
                    at.x.div_euclid(4),
                    at.y.div_euclid(4),
                    resume.after_building,
                );
                parties.entry(key).or_default().push(place);
            } else {
                alone.push(place);
            }
        }
        let targets = self.resume_targets(&due, parties.into_values().collect(), &alone);
        let mut ready = Vec::new();
        for ((id, at, resume), target) in due.into_iter().zip(targets) {
            if let Some(target) = target {
                self.begin_autonomous_attack(id, target, at);
                changed.push(id);
            } else if resume.empty + 1 < EMPTY_LOOKS {
                if let Some(entry) = self.combat.resuming.get_mut(&id) {
                    entry.empty += 1;
                }
            } else {
                self.combat.resuming.remove(&id);
                ready.push((id, resume));
            }
        }
        self.resume_marches(ready, changed);
    }

    /// Whom each soldier in `due` fights next, asked side by side on the
    /// workers. The first of a distant party looks for all of it, a soldier
    /// in `alone` for himself. An enemy whose every melee spot is taken is
    /// not a fight to stand and wait for: the member marches on, as the group
    /// does.
    fn resume_targets(
        &mut self,
        due: &[(EntityId, WorldPosition, Resume)],
        mut parties: Vec<Vec<usize>>,
        alone: &[usize],
    ) -> Vec<Option<EntityId>> {
        self.route_metrics.sector_looks += parties.len() as u64;
        self.route_metrics.sector_support +=
            parties.iter().map(|p| p.len() as u64 - 1).sum::<u64>();
        let shared = parties.len();
        parties.extend(alone.chunks(32).map(<[usize]>::to_vec));
        let parties: Vec<_> = parties.into_iter().enumerate().collect();
        let world = &*self;
        let looks = crate::game_world::parallel::par_map_each(&parties, |(n, party)| {
            let mut look = Look::in_place();
            let mut pick = None;
            let mut found = Vec::with_capacity(party.len());
            for (turn, &place) in party.iter().enumerate() {
                let (id, _, resume) = due[place];
                found.push(if turn > 0 && *n < shared {
                    pick.filter(|&target| world.attack_spot_free(id, target))
                } else {
                    pick = world.probe_for_resume_target(&mut look, id, resume.after_building);
                    pick
                });
            }
            (found, look.scanned())
        });
        let mut targets = vec![None; due.len()];
        for ((_, party), (found, scanned)) in parties.into_iter().zip(looks) {
            self.combat.stats.targeting_scanned += scanned;
            for (place, target) in party.into_iter().zip(found) {
                targets[place] = target;
            }
        }
        targets
    }

    fn resume_one(&mut self, id: EntityId, resume: Resume) {
        let queue = self.move_queues.remove(&id);
        self.formations.returning = Some(resume.slot);
        let moving = self.resume_attack_move(id, resume.slot);
        self.formations.returning = None;
        if moving {
            self.set_formation_marker(id, resume.marker);
            if resume.after_building {
                self.continue_formation_after_building(id);
            }
        }
        if let Some(mut queue) = queue {
            queue.continuing_after_building |= resume.after_building;
            self.move_queues.insert(id, queue);
        }
    }
}

impl GameWorld {
    /// Every army group as a save keeps it: posture, members, where it is
    /// going and the waypoints behind that.
    pub(crate) fn formation_records(&self) -> Vec<FormationRecord> {
        self.formations
            .iter()
            .map(|(&leader, group)| FormationRecord {
                form: group.form,
                members: group.members.iter().map(|member| member.id).collect(),
                destination: if group.breach.is_some() {
                    group.marker.position
                } else {
                    group.destination
                },
                queue: group.queue.iter().map(|marker| marker.leg()).collect(),
                attack_move: group.attack_move,
                pace_limit: group.speed_limit,
                route: self.saved_formation_route(leader, group),
            })
            .collect()
    }

    fn saved_formation_route(
        &self,
        leader: EntityId,
        group: &Group,
    ) -> Option<SavedFormationRoute> {
        let unit = &self.units[self.lookup[&leader]];
        // An arrived group is saved as arrived, so a load issues it no search.
        let ahead = if unit.order.is_none() && group.anchor == group.destination {
            SavedRoute::arrived(group.destination)
        } else {
            SavedRoute::new(unit, group.anchor)?
        };
        // Rear members still need any bends between their cursor and the anchor.
        let start = group
            .members
            .iter()
            .map(|member| member.cursor)
            .fold(group.path_cursor, usize::min);
        let behind = group
            .path
            .points
            .get(start..=group.path_cursor)
            .and_then(|points| points.split_first())
            .map(|(&first, rest)| (first, RoutePoints::pack(first, rest.iter().copied())));
        Some(SavedFormationRoute {
            ahead,
            behind,
            direct: group.direct,
        })
    }

    pub(crate) fn restore_formation_corridor(
        &mut self,
        leader: EntityId,
        saved: &SavedFormationRoute,
    ) {
        let Some((mut group, place)) = self.formations.take(&leader) else {
            return;
        };
        group.direct = saved.direct;
        group.taut_end = group.path.points.last().copied();
        if let Some((first, packed)) = &saved.behind
            && self.config.valid_map_position(*first)
            && let Some(prefix) = packed.unpack(self.config, *first)
        {
            let mut path = path::Path::new(
                std::iter::once(*first).chain(prefix),
                self.group_work.clone(),
            );
            path.push(group.anchor);
            group.progress = path.end();
            group.form_start = group.progress;
            group.path_cursor = path.cursor_at(group.progress);
            for point in group.path.points.into_iter().skip(1) {
                path.push(point);
            }
            group.path = path;
            self.project_members(&mut group);
        }
        self.formations.put(leader, group, place);
    }
}

impl GameWorld {
    /// Contact reactions share an offensive group's ordinary continuation.
    pub(crate) fn offensive_continuation(&self, id: EntityId) -> Option<Resume> {
        let unit = &self.units[*self.lookup.get(&id)?];
        if self.combat.scalar_marches.contains(&id) {
            return unit.order.map(|order| {
                let at = order.destination;
                let marker = self
                    .move_queues
                    .get(&id)
                    .and_then(|queue| queue.current)
                    .unwrap_or_else(|| MovementWaypoint::individual(at, true));
                Resume::new(at, marker)
            });
        }
        let group = self.formations.get(&unit.formation?)?;
        if !group.attack_move || group.settled {
            return None;
        }
        let at = group.members.binary_search_by_key(&id, |m| m.id).ok()?;
        Some(group.resume_at(group.members[at].goal))
    }

    /// A bounded look-ahead point on an admitted movement route. Controllers
    /// can issue ordinary intermediate orders without a second pathfinder.
    #[cfg(test)]
    pub(crate) fn movement_checkpoint(
        &self,
        id: EntityId,
        ahead: i32,
    ) -> Option<(WorldPosition, WorldPosition)> {
        let unit = &self.units[*self.lookup.get(&id)?];
        if let Some(group) = unit
            .formation
            .and_then(|leader| self.formations.get(&leader))
        {
            let progress = (group.progress + i64::from(ahead)).min(group.path.end());
            if progress > group.progress {
                return Some(group.path.point(progress, &mut { group.path_cursor }));
            }
            return (group.path.points.last() == Some(&group.destination))
                .then_some((group.destination, group.travel_heading));
        }
        let order = unit.order?;
        if unit.state.planning {
            return None;
        }
        let mut from = unit.state.position;
        let mut left = i64::from(ahead);
        let mut heading = WorldPosition::new(order.waypoint.x - from.x, order.waypoint.y - from.y);
        for to in std::iter::once(order.waypoint).chain(unit.route.iter().copied()) {
            let length = path::distance(from, to);
            heading = WorldPosition::new(to.x - from.x, to.y - from.y);
            if length >= left {
                return Some((path::step(from, to, left as i32), heading));
            }
            left -= length;
            from = to;
        }
        Some((from, heading))
    }
}

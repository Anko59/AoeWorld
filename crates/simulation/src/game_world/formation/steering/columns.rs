//! Replay experiment. Distant armies march on a column clock. No anchor
//! march, frontier, steering passes or member updates between its turns.
//! A view, opponent or blockage hands the army back to tactical movement.
use super::contact::Contact;
use super::group_ride::include_tile;
use super::*;

type Objective = (PlayerId, bool, i32, i32, i32, i32);

/// Each proposal sees the same start-of-turn positions. Only canonical
/// application can wake another formation or change a contact bucket.
#[derive(Default)]
struct ColumnStep {
    route: std::collections::VecDeque<WorldPosition>,
    moves: Vec<super::group_ride::RideMove>,
    planned: bool,
    limited: bool,
    reused: bool,
    work: u32,
}

enum Decision {
    Local,
    Arrive,
    Wait,
    Walk(Option<WorldPosition>),
}

impl GameWorld {
    /// Vary the column period. The game always marches in columns, so a
    /// zero period is not a mode and is ignored.
    pub fn set_column_turn(&mut self, ticks: u64) {
        if ticks > 0 {
            self.formations.column_turn = ticks;
        }
    }

    /// Run before fair route service so sleeping armies consume no searches.
    pub(crate) fn advance_columns(&mut self, changed: &mut Vec<EntityId>) {
        let turn = self.formations.column_turn;
        if self.vision.human_seats.is_empty() {
            return;
        }
        let probe = self.planning_probe.clone();
        let _span = probe.as_ref().and_then(|p| p.movement_span("columns"));
        self.wake_due_groups();
        self.formations.assembling = true;
        self.assemble_columns();
        self.formations.assembling = false;
        let leaders = self.formations.active.keys().copied().collect::<Vec<_>>();
        let proposed = crate::game_world::parallel::par_map_each(&leaders, |leader| {
            let &index = self.lookup.get(leader)?;
            let group = self.formations.active.get(leader)?;
            let mut step = ColumnStep::default();
            let decision = self.column_decision(index, group, &mut step);
            Some((index, decision, step))
        });
        self.route_metrics.column_proposals += proposed.iter().flatten().count() as u64;
        self.begin_vision_batch();
        for (leader, proposal) in leaders.into_iter().zip(proposed) {
            let Some((index, decision, step)) = proposal else {
                continue;
            };
            let Some(group) = self.formations.active.get(&leader) else {
                continue;
            };
            // Patrols and scouts change direction frequently. Keep them
            // within a second of their paid progress even far from a view.
            let patrol = group.members.len() <= 4;
            let turn = if patrol {
                turn.min(u64::from(self.config.tick_hz))
            } else {
                turn
            };
            let since = group.column_since;
            let goal = group.destination;
            let (num, den) = group.speed;
            let now = self.tick.0;
            self.formations.columns[8] += u64::from(step.planned);
            self.formations.columns[9] += u64::from(step.work);
            self.formations.columns[10] += u64::from(step.reused);
            // Reserve in leader order, like the fast route service. A
            // column whose share of the turn has run out re-enters ordinary
            // tactical service with its destination intact.
            if step.limited {
                self.route_metrics.column_surveys += 1;
                self.route_metrics.survey_legs +=
                    u64::from(matches!(decision, Decision::Walk(Some(_))));
            }
            if step.planned {
                if step.work > self.fast_route_allowance() {
                    self.release_column(leader, index);
                    continue;
                }
                self.charge_fast_route(step.work);
            }
            match decision {
                Decision::Local | Decision::Walk(None) => {
                    self.formations.columns[5] +=
                        u64::from(matches!(decision, Decision::Walk(None)));
                    if step.limited
                        && let Some(g) = self.formations.active.get_mut(&leader)
                        && !std::mem::replace(&mut g.whole_road, true)
                    {
                        self.route_metrics.whole_road_columns += 1;
                    }
                    if since.is_some() {
                        self.release_column(leader, index);
                    }
                    continue;
                }
                Decision::Arrive => {
                    if self.place_arrived_group(leader, changed) {
                        self.finish_column(leader, index);
                    } else if since.is_some() {
                        self.release_column(leader, index);
                    }
                    continue;
                }
                Decision::Wait => {}
                Decision::Walk(Some(at)) => {
                    self.formations.columns[1] += 1;
                    self.formations.columns[2] += step.moves.len() as u64;
                    self.units[index].route = step.route;
                    self.apply_riding_moves(leader, step.moves, changed);
                    let Some(g) = self.formations.active.get_mut(&leader) else {
                        continue;
                    };
                    g.follow_corridor |= step.planned;
                    g.anchor = at;
                    g.path.points[0] = at;
                }
            }
            let mut wake = now + turn;
            if since.is_none() {
                let next = if self.formations.active[&leader].tactical_leg {
                    let Some(order) = self.units[index].order else {
                        continue;
                    };
                    Some(order.waypoint)
                } else {
                    None
                };
                self.formations.columns[0] += 1;
                self.clear_planner(index);
                self.discard_route_lookahead(index);
                let Some(group) = self.formations.active.get_mut(&leader) else {
                    continue;
                };
                // Keep the paid route after a detour. The verified next
                // point belongs at the front of the carrier's private FIFO.
                if let Some(next) = next {
                    self.units[index].route.push_front(next);
                    group.follow_corridor = true;
                    group.tactical_leg = false;
                    self.route_metrics.rejoined_columns += 1;
                } else {
                    self.units[index].route.clear();
                }
                self.units[index].state.planning = false;
                group.progress = 0;
                group.path_cursor = 0;
                group.form_start = 0;
                group.taut_end = None;
                group.path = path::Path::new([group.anchor], self.group_work.clone());
                for m in &mut group.members {
                    m.cursor = 0;
                    m.target_progress = 0;
                    m.progress = 0;
                    m.detour_progress = 0;
                }
                // Spread the first turn in stable leader order.
                wake = if patrol {
                    now + turn - (now + u64::from(leader.0)) % turn
                } else {
                    now + 1 + u64::from(leader.0) % turn
                };
            }
            // Do not wait an entire turn for a short march or arrive
            // early just because the goal is close.
            let g = &self.formations.active[&leader];
            if num > 0 {
                let left = path::distance(g.anchor, goal) as u128;
                let travel = (left * u128::from(den)).div_ceil(u128::from(num)).max(1);
                wake = wake.min(now + travel.min(u128::from(turn)) as u64);
            }
            let Some(group) = self.formations.active.get_mut(&leader) else {
                continue;
            };
            group.column_since = Some(now);
            if let Some(order) = &mut self.units[index].order {
                order.origin = group.anchor;
                order.waypoint = group.anchor;
                order.segment_length = 0;
                order.travelled = 0;
                order.speed_carry = 0;
            }
            self.active_movers.remove(leader);
            self.agenda
                .cancel(crate::game_world::agenda::Phase::Mover, leader);
            self.doze_group(leader, wake, now, false, true);
        }
        self.flush_vision_batch();
    }

    /// Read phase. A clash in the starting snapshot takes priority over
    /// arrival. A contact created by walking wakes the other column through
    /// the ordinary subscriptions, in stable order during application.
    fn column_decision(&self, index: usize, group: &Group, step: &mut ColumnStep) -> Decision {
        if !self.column_candidate(index, group) {
            return Decision::Local;
        }
        let since = group.column_since;
        let at = group.anchor;
        let goal = group.destination;
        let from = at.tile_floor();
        let player = self.units[index].state.player;
        let mut bounds = TileRect::from_xywh(from.x, from.y, 1, 1);
        for m in &group.members {
            include_tile(
                &mut bounds,
                self.units[self.lookup[&m.id]].state.position.tile_floor(),
            );
        }
        // A march through enemy fortifications is exposed to fire,
        // including a plain move that will not attack back.
        let margin = self.column_contact_margin(group);
        let area = TileRect::from_xywh(
            bounds.min.x - margin,
            bounds.min.y - margin,
            bounds.width() + margin * 2,
            bounds.height() + margin * 2,
        );
        match self.contact_in(area, player) {
            Some(Contact::Building) => return Decision::Local,
            Some(Contact::Unit) if group.attack_move => return Decision::Local,
            _ => {}
        }
        // Final placement uses the same slot safety and landing-contact
        // checks as a rider. Leave a refused landing to the tactical loop.
        let distance = path::distance(at, goal);
        let now = self.tick.0;
        let (num, den) = group.speed;
        let elapsed = now.saturating_sub(since.unwrap_or(now));
        let reach = (u128::from(elapsed) * u128::from(num) / u128::from(den.max(1))) as i64;
        if distance <= reach && self.ride_segment_clear(self.units[index].state.kind, at, goal) {
            return Decision::Arrive;
        }
        if elapsed == 0 {
            return Decision::Wait;
        }
        Decision::Walk(self.column_step(group, index, reach, elapsed, step))
    }

    fn column_candidate(&self, carrier: usize, g: &Group) -> bool {
        !g.settled
            && g.queue.is_empty()
            && g.breach.is_none()
            && !g.continuing_after_building
            && self.units[carrier].order.is_some()
            // A tactical detour can go back on the march clock once the
            // carrier has actually advanced and holds the next bend. Keep
            // locked, short and unplanned final approaches on normal duty.
            && (!g.tactical_leg || (g.progress>=2048
                && !self.units[carrier].state.planning
                && !self.units[carrier].route.is_empty()
                && path::distance(g.anchor,g.destination)>8*1024))
            && !self.watched_tile(g.anchor.tile_floor())
            && (path::distance(g.anchor, g.destination) > 12 * 1024
                || !self.watched_tile(g.destination.tile_floor()))
            && g.members.iter().all(|m| {
                !m.detached
                    && self.lookup.get(&m.id).is_some_and(|&i| {
                        let u = &self.units[i].state;
                        u.hp != 0
                            && !u.kind.is_naval()
                            && u.kind != UnitKind::Villager
                            && !self.embarked(m.id)
                            && self.unseen_bystander(i)
                    })
            })
    }

    /// Fold scattered small orders into one formation. Keep queues, breach
    /// requests, combatants, workers, naval units and visible armies separate.
    fn assemble_columns(&mut self) {
        let mut batches = BTreeMap::<Objective, (WorldPosition, Vec<EntityId>)>::new();
        for (&leader, g) in &self.formations.active {
            if g.column_since.is_some()
                || g.members.len() > 8
                || g.speed_limit.is_some()
                || g.tactical_leg
                || g.members
                    .iter()
                    .any(|m| self.move_queues.contains_key(&m.id))
            {
                continue;
            }
            let Some(&i) = self.lookup.get(&leader) else {
                continue;
            };
            if !self.column_candidate(i, g) {
                continue;
            }
            let a = g.anchor.tile_floor();
            let d = g.destination.tile_floor();
            let key = (
                self.units[i].state.player,
                g.attack_move,
                a.x / 12,
                a.y / 12,
                d.x / 6,
                d.y / 6,
            );
            let (_, ids) = batches
                .entry(key)
                .or_insert_with(|| (g.destination, Vec::new()));
            ids.extend(g.members.iter().map(|m| m.id));
        }
        for ((player, attack, ..), (goal, ids)) in batches {
            for batch in ids.chunks(64) {
                if batch.len() < 2 {
                    continue;
                }
                let head = self.units[self.lookup[&batch[0]]].formation;
                if batch
                    .iter()
                    .all(|id| self.units[self.lookup[id]].formation == head)
                {
                    continue;
                }
                if self
                    .issue_formation_move(player, batch, Formation::Line, goal, false, attack)
                    .is_ok()
                {
                    self.formations.columns[6] += 1;
                    self.formations.columns[7] += batch.len() as u64;
                }
            }
        }
    }

    fn finish_column(&mut self, leader: EntityId, index: usize) {
        self.clear_planner(index);
        self.discard_route_lookahead(index);
        self.units[index].order = None;
        self.units[index].route.clear();
        self.units[index].state.planning = false;
        self.active_movers.remove(leader);
        self.agenda
            .cancel(crate::game_world::agenda::Phase::Mover, leader);
        if let Some(mut group) = self.formations.remove(&leader) {
            group.anchor = group.destination;
            group.progress = group.path.end();
            group.settled = true;
            group.column_since = None;
            self.formations.columns[3] += group.members.len() as u64;
            self.formations.insert(leader, group);
        }
    }

    fn release_column(&mut self, leader: EntityId, index: usize) {
        let Some(g) = self.formations.active.get_mut(&leader) else {
            return;
        };
        g.column_since = None;
        // Give local navigation the lead. A return to strategic travel
        // requires both progress and the actual remaining detour.
        g.tactical_leg = true;
        self.formations.columns[4] += 1;
        if self.units[index].order.is_some() {
            // The unconsumed strategic corridor starts at the last
            // strategic anchor. Tactical route service will rebuild it.
            self.units[index].route.clear();
            let needs_route = self.has_route_navigation();
            if !needs_route && let Some(order) = &mut self.units[index].order {
                order.waypoint = order.destination;
                order.segment_length = path::distance(order.origin, order.destination) as u32;
            }
            self.units[index].state.planning = needs_route;
            self.units[index].planning_since = self.tick.0;
            self.units[index].fast_route_tried = false;
            self.active_movers.insert(leader);
        }
    }

    /// Move the shared anchor once for the elapsed time. Each member walks
    /// toward its translated slot through clear ground. A blocked front or a
    /// column with no moving members requests a normal tactical route.
    fn column_step(
        &self,
        g: &Group,
        index: usize,
        reach: i64,
        elapsed: u64,
        step: &mut ColumnStep,
    ) -> Option<WorldPosition> {
        if reach == 0 {
            return None;
        }
        let at = self.column_front(index, g, reach, step)?;
        if at == g.anchor || self.watched_tile(at.tile_floor()) {
            return None;
        }
        step.moves = self.column_landings(g, at, elapsed)?;
        Some(at)
    }

    /// Steer the entire company along one leg. Reuse its FIFO until the
    /// direction changes, the leg ends or new ground blocks the next step.
    /// This route is private to the dormant carrier. Only the ordinary
    /// scheduler may own its planner once the group wakes for combat.
    fn column_front(
        &self,
        index: usize,
        g: &Group,
        reach: i64,
        step: &mut ColumnStep,
    ) -> Option<WorldPosition> {
        let from = g.anchor;
        let goal = g.destination;
        let u = self.units[index].state;
        let mut at = from;
        let mut left = reach;
        let route = &mut step.route;
        route.clone_from(&self.units[index].route);
        if route.is_empty() {
            let direct = path::step(from, goal, reach as i32);
            if !g.follow_corridor
                && self.ride_segment_clear(u.kind, from, direct)
                && self.building_step_clear(from.tile_floor(), direct.tile_floor())
            {
                return Some(direct);
            }
            // A wall or bend: request the next reachable entrance only.
            let mut planner = crate::game_world::route_scheduler::leg_planner(
                from.tile_floor(),
                goal.tile_floor(),
            );
            if !g.whole_road {
                planner.scout_first_leg();
            }
            // The planner hands its road out in short pieces. Keep them until
            // one ends nearer the goal than this search began: a new search
            // starts straight at the goal, so from a road dropped halfway
            // round a wall it led back to the wall, again and again. With
            // every search ending nearer, an army cannot walk to and fro.
            let start = path::distance(from, goal);
            while route
                .back()
                .is_none_or(|&end| path::distance(end, goal) >= start)
            {
                let left = self.fast_route_allowance().saturating_sub(planner.work());
                let leg =
                    self.poll_world_route_planner(&mut planner, left, &|| false, u.kind, u.player);
                let aoe_map::RoutePlannerPoll::Path(path) = leg else {
                    break;
                };
                route.extend(
                    path.tiles
                        .into_iter()
                        .skip(1)
                        .filter_map(|t| WorldPosition::from_tile_center(t).ok()),
                );
            }
            step.planned = true;
            step.limited = planner.scout_limited();
            step.work = planner.work();
            if route.is_empty() {
                return None;
            }
        } else {
            step.reused = true;
        }
        while left > 0
            && let Some(&next) = route.front()
        {
            let to = path::step(at, next, left as i32);
            if !self.ride_segment_clear(u.kind, at, to)
                || !self.building_step_clear(at.tile_floor(), to.tile_floor())
            {
                return None;
            }
            left -= path::distance(at, to);
            at = to;
            if to != next {
                break;
            }
            route.pop_front();
        }
        Some(at)
    }
}

//! Distant armies march on a column clock. No anchor
//! march, frontier, steering passes or member updates between its turns.
//! A view, opponent or blockage hands the army back to tactical movement.
use super::*;
use crate::game_world::economy::{road_cost, road_reach};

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
    /// Only the walk spends the leg allowance. A long road comparison
    /// still counts in total work, even if it offered no better way.
    walk_work: u32,
    /// An enemy stands within sight of the next stretch of the march.
    near: bool,
    /// The distance the anchor walked, and what it paid for it: less on a
    /// road.
    walked: (i64, i64),
    /// The search proved there is no way; with the nearest tile it reached.
    sealed: Option<Option<TileCoord>>,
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
        let assembling = probe
            .as_ref()
            .and_then(|p| p.movement_span("columns_assemble"));
        self.wake_due_groups();
        self.formations.assembling = true;
        self.assemble_columns();
        self.formations.assembling = false;
        drop(assembling);
        let looking = probe.as_ref().and_then(|p| p.movement_span("columns_look"));
        self.march_looks(changed);
        drop(looking);
        let proposing = probe
            .as_ref()
            .and_then(|p| p.movement_span("columns_propose"));
        let leaders = self.formations.active.keys().copied().collect::<Vec<_>>();
        let proposed = crate::game_world::parallel::map_with_grain(&leaders, 1, |leader| {
            let &index = self.lookup.get(leader)?;
            let group = self.formations.active.get(leader)?;
            let mut step = ColumnStep::default();
            let decision = self.column_decision(index, group, &mut step);
            // A small patrol at risk of contact can only shorten its
            // configured turn. Larger companies keep their column clock.
            if group.members.len() <= 4
                && turn > 2 * u64::from(self.config.tick_hz)
                && matches!(decision, Decision::Wait | Decision::Walk(Some(_)))
            {
                step.near = self.march_threatened(index, group);
            }
            Some((index, decision, step))
        });
        drop(proposing);
        let _applying = probe
            .as_ref()
            .and_then(|p| p.movement_span("columns_apply"));
        self.route_metrics.column_proposals += proposed.iter().flatten().count() as u64;
        let deciding = self.ride_span("columns_settle");
        self.begin_vision_batch();
        let mut placed = Vec::new();
        let mut dozes = Vec::new();
        for (leader, proposal) in leaders.into_iter().zip(proposed) {
            let Some((index, decision, step)) = proposal else {
                continue;
            };
            let Some(group) = self.formations.active.get(&leader) else {
                continue;
            };
            // Patrols and scouts change direction frequently. Keep them
            // within two seconds of their paid progress even far from a view.
            let patrol = group.members.len() <= 4;
            let since = group.column_since;
            let goal = group.destination;
            let (num, den) = group.speed;
            let turn = if step.near {
                turn.min(2 * u64::from(self.config.tick_hz))
            } else {
                turn
            };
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
                if step.walk_work > self.fast_route_allowance() {
                    self.release_column(leader, index);
                    continue;
                }
                self.charge_fast_route(step.walk_work);
            }
            match decision {
                Decision::Local | Decision::Walk(None) => {
                    if let Decision::Walk(None) = decision {
                        // Proved once: the army halts at the nearest ground it
                        // can reach instead of searching the same land again.
                        if let Some(nearest) = step.sealed {
                            if since.is_some()
                                && let Some(g) = self.formations.active.get_mut(&leader)
                            {
                                g.column_since = None;
                            }
                            self.group_route_failed(
                                index,
                                Some(crate::GameWorldError::Unreachable),
                                0,
                                nearest,
                                changed,
                            );
                            continue;
                        }
                    }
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
                    if let Some(g) = self.formations.active.get_mut(&leader) {
                        g.column_since = Some(now);
                    }
                    if self.place_arrived_group(leader, changed) {
                        self.finish_column(leader, index);
                    } else {
                        self.release_column(leader, index);
                    }
                    continue;
                }
                Decision::Wait => {}
                Decision::Walk(Some(at)) => {
                    self.formations.columns[1] += 1;
                    self.formations.columns[2] += step.moves.len() as u64;
                    self.units[index].route = step.route;
                    self.place_riding_moves(leader, step.moves, &mut placed);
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
                // Spread departures across one ordinary group ride. A
                // company rejoining after a detour is already moving.
                let first = if next.is_some() {
                    turn
                } else {
                    turn.min(self.config.ticks(super::group_ride::GROUP_RIDE_TICKS))
                };
                wake = if patrol {
                    now + first - (now + u64::from(leader.0)) % first
                } else {
                    now + 1 + u64::from(leader.0) % first
                };
            }
            // Do not wait an entire turn for a short march or arrive
            // early just because the goal is close.
            let g = &self.formations.active[&leader];
            if num > 0 {
                let mut left = path::distance(g.anchor, goal) as u128;
                if self.on_road(self.units[index].state.kind, g.anchor) {
                    left = u128::from(road_cost(left as u64));
                }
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
            dozes.push((leader, wake));
        }
        drop(deciding);
        let placing = self.ride_span("columns_place");
        let steps = self.set_places(placed, changed);
        drop(placing);
        let tracking = self.ride_span("columns_track");
        self.track_strides(&steps);
        drop(tracking);
        let dozing = self.ride_span("columns_doze");
        // A tracked step wakes its column: they sleep once all are tracked.
        for (leader, wake) in dozes {
            self.doze_group(leader, wake, self.tick.0, false, true);
        }
        drop(dozing);
        let _seeing = self.ride_span("columns_see");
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
        // Final placement uses the same slot safety and landing-contact
        // checks as a rider. Leave a refused landing to the tactical loop.
        if self.units[index].order.is_none() {
            // The carrier is there; only slots are left to take.
            return if at == goal {
                Decision::Arrive
            } else {
                Decision::Local
            };
        }
        let distance = path::distance(at, goal);
        let now = self.tick.0;
        let (num, den) = group.speed;
        let elapsed = now.saturating_sub(since.unwrap_or(now));
        let mut reach = (u128::from(elapsed) * u128::from(num) / u128::from(den.max(1))) as i64;
        if group.breach.is_some() {
            // It halts short of the building and forms up to strike it.
            reach = reach.min((distance - 8 * 1024).max(0));
        }
        if distance <= reach && self.ride_segment_clear(self.units[index].state.kind, at, goal) {
            return Decision::Arrive;
        }
        if elapsed == 0 {
            return Decision::Wait;
        }
        Decision::Walk(self.column_step(group, index, reach, elapsed, step))
    }

    fn column_candidate(&self, carrier: usize, g: &Group) -> bool {
        self.can_march_together(carrier, g, |_, _| {})
    }

    fn can_march_together(
        &self,
        carrier: usize,
        g: &Group,
        mut visit: impl FnMut(TileCoord, bool),
    ) -> bool {
        // A group with a queue stays on ordinary group riding through the
        // joint. Only the final leg can use column placement.
        if g.settled || !g.queue.is_empty() || self.tick.0 < g.column_from {
            return false;
        }
        // A person's orders keep their separate destinations, formation
        // and tactical route even when the camera moves away.
        if self
            .vision
            .human_seats
            .contains(&self.units[carrier].state.player)
        {
            return false;
        }
        // A detour belongs to tactical navigation until the carrier has
        // made progress and holds a verified next bend. Otherwise rejoining
        // would clear a live planner and treat a placeholder as a waypoint.
        if g.tactical_leg
            && (g.progress < 2048
                || self.units[carrier].state.planning
                || self.units[carrier].route.is_empty()
                || path::distance(g.anchor, g.destination) <= 8 * 1024)
        {
            return false;
        }
        // A march to a breach is a march like any other until its army stands
        // near enough to strike the building in its way.
        if g.breach.is_some() {
            let left = path::distance(g.anchor, g.destination);
            if left <= 10 * 1024 {
                return false;
            }
        }
        if self.watched_tile(g.anchor.tile_floor()) {
            return false;
        }
        if path::distance(g.anchor, g.destination) <= 12 * 1024
            && self.watched_tile(g.destination.tile_floor())
        {
            return false;
        }
        for m in &g.members {
            let Some(&i) = self.lookup.get(&m.id) else {
                return false;
            };
            let u = &self.units[i].state;
            if u.hp == 0 {
                return false;
            }
            if u.kind.is_naval() {
                return false;
            }
            if u.kind == UnitKind::Villager {
                return false;
            }
            if self.embarked(m.id) {
                return false;
            }
            let tile = u.position.tile_floor();
            if self.watched_tile(tile) {
                return false;
            }
            visit(tile, m.detached);
        }
        true
    }

    /// Fold scattered small orders into one formation. The parts of one order
    /// stay that order, and its men keep their places. Keep queues, breach
    /// requests, combatants, workers, naval units and visible armies separate.
    fn assemble_columns(&mut self) {
        let mut batches = BTreeMap::<Objective, (WorldPosition, Vec<(EntityId, Resume)>)>::new();
        for (&leader, g) in &self.formations.active {
            if g.column_since.is_some()
                || g.members.len() > 8
                || g.speed_limit.is_some()
                || g.members.iter().any(|m| m.detached)
                || g.tactical_leg
                || g.breach.is_some()
                || g.continuing_after_building
                || g.members
                    .iter()
                    .any(|m| self.move_queues.contains_key(&m.id))
            {
                continue;
            }
            let Some(&i) = self.lookup.get(&leader) else {
                continue;
            };
            if self.units[i].order.is_none() || !self.column_candidate(i, g) {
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
            let (_, men) = batches
                .entry(key)
                .or_insert_with(|| (g.destination, Vec::new()));
            men.extend(g.members.iter().map(|m| (m.id, g.resume_at(m.goal))));
        }
        for ((player, attack, ..), (goal, men)) in batches {
            for batch in men.chunks(64) {
                if batch.len() < 2 {
                    continue;
                }
                let head = self.units[self.lookup[&batch[0].0]].formation;
                if batch
                    .iter()
                    .all(|(id, _)| self.units[self.lookup[id]].formation == head)
                {
                    continue;
                }
                let order = Self::one_order(batch);
                let goal = order.map_or(goal, |order| order.position);
                let ids = batch.iter().map(|(id, _)| *id).collect::<Vec<_>>();
                if self
                    .issue_formation_move(player, &ids, Formation::Line, goal, false, attack)
                    .is_ok()
                {
                    if let Some(order) = order {
                        self.keep_places(batch, order);
                        self.set_formation_marker(ids[0], order);
                    }
                    self.formations.columns[6] += 1;
                    self.formations.columns[7] += batch.len() as u64;
                }
            }
        }
    }
}

mod front;
mod look;

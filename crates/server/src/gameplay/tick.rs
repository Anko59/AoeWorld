use super::fanout::{self, AI_FOG_TICKS, Built, Changed, View, build_for_seats};
use super::{GameplayService, Session, deliver::deliver_on, probe::handoff};
use aoe_core::PlayerId;
use aoe_protocol::GameplayServerMessage;
use aoe_simulation::OrderIssuer;
use fanout::observation::{Marks, observation_due};
use std::collections::BTreeMap;
use tokio::sync::{OwnedMutexGuard, oneshot};

#[path = "tick/intake.rs"]
mod intake;
#[path = "tick/owed.rs"]
mod owed;
pub(super) use intake::{Intake, IntakeOrder};
type Acks = BTreeMap<u64, Vec<GameplayServerMessage>>;
type Resources = (Vec<super::resources::ResourceUpdate>, Vec<u64>);

/// The next tick's commands, taken by an overlapped delivery before it
/// started, so that tick need not wait for the session lock.
#[derive(Default)]
pub(super) struct Overlap(std::sync::Mutex<Option<oneshot::Receiver<Intake>>>);

impl GameplayService {
    pub async fn tick(&self) {
        self.step(false, None).await;
    }

    /// One scheduled tick. With `overlap` (the server is behind its clock)
    /// this tick's views are delivered while the next tick applies its
    /// orders and advances: delivery needs the sessions, not the world. So is
    /// a tick whose delivery would run past `next`, when the next one is due.
    pub async fn tick_overlapped(&self, overlap: bool, next: Option<std::time::Instant>) {
        self.step(overlap, next).await;
    }

    fn intake(&self, sessions: &mut BTreeMap<u64, Session>) -> Intake {
        let mut taken = Intake::default();
        // Session IDs and accepted sequence numbers are already ordered.
        // Drain each ready prefix so a command cannot overtake its own terrain work.
        for (&id, session) in sessions.iter_mut() {
            taken.everything |= session.everything;
            if session.rust_ai && session.subscription.is_some() {
                let seat = (id, session.viewer, session.observation_period);
                taken.seats.push(seat);
            }
            while session
                .pending
                .front()
                .is_some_and(super::QueuedCommand::ready)
            {
                let Some(command) = session.pending.pop_front() else {
                    break;
                };
                let issuer = if !session.ai {
                    OrderIssuer::Player
                } else if session.rust_ai {
                    OrderIssuer::RustAi
                } else {
                    OrderIssuer::ExternalAi
                };
                taken.orders.push(IntakeOrder {
                    session_id: id,
                    player: session.viewer,
                    issuer,
                    command: command.into_pending(),
                });
            }
        }
        // A recorded game brings its own orders; its watchers give none.
        if let Some(recorded) = self.recorded_intake() {
            taken.orders = recorded;
        }
        taken
    }

    async fn step(&self, overlap: bool, next: Option<std::time::Instant>) {
        let started = std::time::Instant::now();
        let stashed = self
            .overlap
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        let Intake {
            orders: mut pending,
            seats: rust_seats,
            everything,
        } = match stashed {
            Some(taken) => taken.await.unwrap_or_else(|_| {
                tracing::error!("overlapped delivery lost the next tick's commands");
                Intake::default()
            }),
            None => self.intake(&mut *handoff::acquire("intake_lock", self.sessions.lock()).await),
        };
        self.probe.phase("sessions", started.elapsed());
        let started = std::time::Instant::now();
        let mut world = self.world.clone().write_owned().await;
        self.probe.phase("world_lock", started.elapsed());
        let started = std::time::Instant::now();
        self.council.intake(self, &world, &mut pending);
        let council = self.council.clone();
        let order_count = pending.len();
        // The tick at intake, before orders and advancement.
        let barrier = world.tick().0;
        let seat_log = self.ai_seats.log_handle();
        let human_players: Vec<_> = self
            .slots
            .iter()
            .filter(|s| s.human)
            .map(|s| s.player)
            .collect();
        let views: Vec<_> = self
            .human_views
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .copied()
            .collect();
        let recorded = self.record_inputs(&pending);
        // Attack-position and construction validation can be CPU work. Keep
        // it off the async runtime so one order cannot starve socket I/O.
        let advance = self.advancement();
        let probe = self.probe.clone();
        let applied = handoff::blocking("orders_and_advance", order_count, move || {
            let mut acknowledgements = BTreeMap::<u64, Vec<GameplayServerMessage>>::new();
            world.set_human_views(&views);
            let all = everything || world.fog_disabled();
            world.track_all_buildings(all);
            let recruits = intake::take_recruits(&mut pending);
            let orders = pending.iter().map(|o| (o.player, &o.command.action));
            let mut prepared = super::commands::prepare_batch(&world, orders);
            for IntakeOrder {
                session_id,
                player,
                issuer,
                command,
            } in pending
            {
                let prepared = prepared.next().flatten();
                let sequence = command.sequence;
                let order = (issuer == OrderIssuer::RustAi && seat_log.is_some())
                    .then(|| serde_json::to_string(&command.action).unwrap_or_default());
                let result = world.with_order_issuer(issuer, |w| {
                    w.record_order_decisions(command.action.decision_count());
                    super::commands::apply_prepared(w, player, command.action, prepared)
                });
                let tick = world.tick();
                if let (Some(order), Some(log)) = (order, &seat_log) {
                    crate::gameplay_match::record_applied(
                        log,
                        crate::gameplay_match::AppliedOrder {
                            tick: tick.0,
                            player,
                            sequence,
                            result,
                            order,
                        },
                    );
                }
                if session_id == u64::MAX - 1 {
                    council.verdict(sequence, result);
                    continue;
                }
                acknowledgements.entry(session_id).or_default().push(
                    GameplayServerMessage::CommandAck {
                        sequence,
                        result,
                        applied_tick: tick,
                    },
                );
            }
            probe.phase("orders", started.elapsed());
            let advance_started = std::time::Instant::now();
            advance(&mut world);
            intake::train(&mut world, recruits, &council);
            probe.record(advance_started.elapsed(), order_count);
            (world, acknowledgements)
        })
        .await;
        let Ok((mut world, acknowledgements)) = applied else {
            tracing::error!("gameplay tick worker failed");
            return;
        };
        self.probe.searched(world.region_stats().searched);
        if let Some(commands) = recorded
            && world.tick().0 != barrier
            && let Err(error) = self.record_finished(world.tick().0 - 1, commands, &world)
        {
            tracing::error!(%error, "command recording failed");
            return;
        }
        if world.tick().0 != barrier && world.tick().0.is_multiple_of(ROUTE_LOG_TICKS) {
            log::route_scheduler(&world);
        }
        // Socket AI players keep their building changes until a view is due.
        let ai_due = world.tick().0 != barrier
            && (world.relic_winner().is_some() || world.tick().0.is_multiple_of(AI_VIEW_TICKS));
        let due_seats: std::collections::BTreeSet<u64> = rust_seats
            .iter()
            .filter(|(id, _, period)| {
                world.tick().0 != barrier && observation_due(world.tick().0, *id, *period)
            })
            .map(|(id, _, _)| *id)
            .collect();
        let due_viewers: std::collections::BTreeSet<PlayerId> = rust_seats
            .iter()
            .filter(|(id, _, _)| due_seats.contains(id))
            .map(|(_, viewer, _)| *viewer)
            .collect();
        let known = if ai_due {
            world.take_remembered_building_changes()
        } else {
            world.take_remembered_building_changes_of(|player| {
                human_players.contains(&player) || due_viewers.contains(&player)
            })
        };
        let mut changes = Changed {
            known,
            all: world.take_all_building_changes(),
        };
        // A Rust seat's mirror learns its buildings from changes kept since
        // its last observation, however few ticks it skipped.
        for (id, viewer, _) in &rust_seats {
            if let Some(ids) = changes.known.get(viewer) {
                self.ai_seats.note_buildings(*id, ids);
            }
        }
        // Taken before others can read the new tick: a camera that finds no
        // frame knows that a tick is on its way to the clients.
        let last = self.fanout_probe.take_last_frame();
        // Views only read the world. Writers can queue while the workers build them.
        let world = world.downgrade();
        let started = std::time::Instant::now();
        let mut held = BTreeMap::new();
        let views = {
            let mut sessions = handoff::acquire("views_lock", self.sessions.lock()).await;
            owed::owe_buildings(&mut sessions, &world, ai_due, &changes.all);
            sessions
                .iter_mut()
                .filter_map(|(id, session)| {
                    let now = world.tick();
                    // The minimap waits for room by itself.
                    let map = super::minimap::map_due(now, session.viewer);
                    (self.catch_up(&world, *id, session, true) || session.ai || map)
                        .then_some((id, &*session))
                })
                .filter(|(id, session)| {
                    if session.rust_ai {
                        return due_seats.contains(*id);
                    }
                    ai_due || !session.ai
                })
                .filter_map(|(id, session)| {
                    let mut seen = view(*id, session)?;
                    if session.rust_ai {
                        let marks = session
                            .resource_revision
                            .zip(session.resource_vision_revision);
                        // Keep the baseline alive across the worker handoff.
                        held.insert(*id, (marks, session.resident_resources.clone()));
                        // A stale fog mask would mark a remembered building as live.
                        let told = session.ai_fog_tick.map(|t| t.0);
                        let lost = seen
                            .vision
                            .is_some_and(|v| world.lost_building_since(seen.viewer, v));
                        if !lost && told.is_some_and(|t| world.tick().0 < t + AI_FOG_TICKS) {
                            seen.vision = Some(seen.sight(&world).revision(&world));
                        }
                    }
                    Some(seen)
                })
                .map(|mut view| {
                    if view.watch_towns {
                        // Changes since the last observation, or all of them.
                        view.fog_disabled = Some(world.fog_disabled());
                        view.rebuild |= world.fog_disabled();
                        if view.rebuild {
                            self.ai_seats.take_buildings(view.session_id);
                        } else {
                            changes
                                .known
                                .insert(view.viewer, self.ai_seats.take_buildings(view.session_id));
                        }
                    }
                    view
                })
                .collect::<Vec<_>>()
        };
        self.probe.phase("sessions", started.elapsed());
        let fanout_started = std::time::Instant::now();
        let slots = self.slots.clone();
        let seats: BTreeMap<u64, fanout::observation::Seat> = views
            .iter()
            .filter(|view| view.watch_towns)
            .map(|view| {
                let (resources, resident) = held.remove(&view.session_id).unwrap_or_default();
                let seat = fanout::observation::Seat {
                    region: view.subscription.region,
                    resources,
                    resident,
                };
                (view.session_id, seat)
            })
            .collect();
        let seat_ids: std::collections::BTreeSet<u64> = seats.keys().copied().collect();
        let built = handoff::blocking("views", views.len(), move || {
            let built = build_for_seats(&world, &slots, &views, &changes, last, &seats);
            built.map(|mut built| {
                let seen =
                    fanout::observation::take_observations(&world, &slots, &mut built, &seats);
                (world, built, seen)
            })
        })
        .await
        .ok()
        .flatten();
        let Some((world, built, mut observed)) = built else {
            tracing::error!("gameplay fan-out worker failed");
            // The tick's building changes were taken and are lost: every
            // session rebuilds its building baseline.
            for session in self.sessions.lock().await.values_mut() {
                session.rebuild_buildings = true;
            }
            return;
        };
        self.probe.phase("fanout_wait", fanout_started.elapsed());
        let observed_ids: std::collections::BTreeSet<u64> =
            observed.iter().map(|taken| taken.session).collect();
        let mut marks: BTreeMap<u64, Marks> = observed
            .iter_mut()
            .map(|taken| {
                let fog_tick = taken.observation.fog.as_ref().map(|fog| fog.tick);
                (
                    taken.session,
                    (taken.vision, taken.resources, fog_tick, taken.known.take()),
                )
            })
            .collect();
        self.ai_seats.offer(
            observed
                .into_iter()
                .map(|taken| (taken.session, taken.observation))
                .collect(),
        );
        self.fanout_probe
            .record_unit_frame(built.frame.visited(), built.frame.work());
        let mut sessions =
            handoff::acquire("delivery_lock", self.sessions.clone().lock_owned()).await;
        // Kept under the sessions' lock: whoever takes that next and finds the
        // frame sees this tick delivered.
        self.fanout_probe.keep_frame(built.frame.clone());
        for (id, session) in sessions.iter_mut().filter(|(_, s)| s.rust_ai) {
            // Built whole above, or kept as changes from now on.
            if let Some((vision, resources, fog_tick, known)) = marks.remove(id) {
                if fog_tick.is_some() {
                    // Held only as far as fog was sent, or the next due send
                    // would see no change.
                    session.vision_revision = Some(vision);
                    session.ai_fog_tick = fog_tick;
                }
                if let Some(known) = known {
                    session.resident_resources = std::sync::Arc::new(known);
                }
                session.resource_vision_revision = resources.map(|(_, vision)| vision);
                session.resource_revision = resources.map(|(revision, _)| revision);
            }
            if seat_ids.contains(id) {
                session.rebuild_buildings = !observed_ids.contains(id);
            }
        }
        let late = next.is_some_and(|next| std::time::Instant::now() + DELIVERY_ROOM >= next);
        if overlap || late {
            // Resources read the world this tick stepped to, so they are
            // built before the next tick may take the world, and sent after
            // the views as on an ordinary tick.
            let started = std::time::Instant::now();
            let resources = self.resource_updates(&world, &mut sessions);
            drop(world);
            self.probe.phase("resources", started.elapsed());
            let (send, taken) = oneshot::channel();
            *self
                .overlap
                .0
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = Some(taken);
            let service = self.clone();
            tokio::spawn(async move {
                service
                    .finish(sessions, built, acknowledgements, Some((send, resources)))
                    .await;
            });
        } else {
            drop(world);
            self.finish(sessions, built, acknowledgements, None).await;
        }
        let started = std::time::Instant::now();
        self.prefetch_routes().await;
        self.probe.phase("prefetch", started.elapsed());
    }

    /// Delivers a tick's views and resources. An overlapped delivery first
    /// takes the next tick's commands, so that tick can start at once.
    async fn finish(
        &self,
        mut sessions: OwnedMutexGuard<BTreeMap<u64, Session>>,
        built: Built,
        acknowledgements: Acks,
        next: Option<(oneshot::Sender<Intake>, Resources)>,
    ) {
        let overlapped = next.is_some();
        let mut resources = None;
        if let Some((next, built_resources)) = next {
            let _ = next.send(self.intake(&mut sessions));
            resources = Some(built_resources);
        }
        let delivery_started = std::time::Instant::now();
        handoff::count(
            if overlapped {
                "overlapped_delivery"
            } else {
                "delivery"
            },
            built.sessions.len(),
        );
        let mut failed = deliver_on(&mut sessions, &built, acknowledgements, !overlapped);
        if let Some((ready, closed)) = resources {
            failed.extend(closed);
            failed.extend(super::resources::send_resources(&mut sessions, ready));
        }
        drop(sessions);
        for id in failed {
            self.disconnect(id).await;
        }
        for (name, took) in built.stage_times() {
            self.probe.phase(name, took);
        }
        let [viewers, frame, _, sessions, _] = built.phases;
        self.probe.phase("delivery", delivery_started.elapsed());
        self.fanout_probe
            .record([viewers, frame, sessions, delivery_started.elapsed()]);
        if !overlapped {
            let started = std::time::Instant::now();
            self.publish_resources().await;
            self.probe.phase("resources", started.elapsed());
        }
    }
}

/// The time kept for delivering a tick before the next one is due.
const DELIVERY_ROOM: std::time::Duration = std::time::Duration::from_millis(12);

pub(super) fn view(session_id: u64, session: &Session) -> Option<View> {
    // A Rust seat holds no baseline: its view is built whole each time.
    session.subscription.map(|subscription| View {
        session_id,
        subscription,
        vision: session.vision_revision,
        met_count: session.met_count(),
        fog_disabled: session
            .resident_fog
            .as_ref()
            .map(|fog| fog.disabled)
            .filter(|_| !session.rust_ai),
        everything: session.everything,
        viewer: session.viewer,
        primary: session.primary_unit_id,
        ai: session.ai,
        watch_towns: session.rust_ai,
        rebuild: session.rebuild_buildings,
    })
}

#[path = "tick/tests/everything.rs"]
#[cfg(test)]
mod everything;
#[path = "tick/log.rs"]
mod log;
#[path = "tick/tests/moving.rs"]
#[cfg(test)]
mod moving;
#[path = "tick/tests/rebuild.rs"]
#[cfg(test)]
mod rebuild;
#[path = "tick/tests/scenario.rs"]
#[cfg(test)]
mod scenario;
#[path = "tick/tests/spectator.rs"]
#[cfg(test)]
mod spectator;
#[path = "tick/tests.rs"]
#[cfg(test)]
mod tests;

/// Ticks between two views of an AI session; divides the AI fog and
/// heartbeat periods, so those still land on a viewed tick.
pub(super) const AI_VIEW_TICKS: u64 = 2;

/// Route-scheduler occupancy is logged once a minute at 20 Hz.
const ROUTE_LOG_TICKS: u64 = 1_200;

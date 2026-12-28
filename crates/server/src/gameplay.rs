pub(crate) mod council;
use aoe_core::{EntityId, PlayerId, Seed, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::{
    GameplayServerMessage, MAX_ACK_HISTORY, MAX_PENDING_COMMANDS_GLOBAL,
    MAX_PENDING_COMMANDS_PER_CONNECTION, MAX_SUBSCRIBED_UNITS, MAX_SUBSCRIPTION_TILES, MapMetadata,
};
use aoe_simulation::{GameWorld, GameWorldError, NavigationCacheUsage};
use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::AtomicU64},
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, RwLock};
#[path = "gameplay/arena.rs"]
pub(crate) mod arena;
#[path = "gameplay/commands.rs"]
mod commands;
pub(crate) use commands::SelectionMove;
#[path = "gameplay/deliver.rs"]
mod deliver;
#[path = "gameplay/diplomacy/mod.rs"]
mod diplomacy;
#[path = "gameplay/economy.rs"]
mod economy;
#[path = "gameplay/fanout.rs"]
mod fanout;
#[path = "gameplay/fog.rs"]
mod fog;
#[path = "gameplay/frame.rs"]
mod frame;
#[path = "gameplay/economy/minimap.rs"]
mod minimap;
#[path = "gameplay/preparation.rs"]
mod preparation;
#[path = "gameplay/probe.rs"]
pub(crate) mod probe;
pub mod replay;
#[path = "gameplay/scenarios/mod.rs"]
mod scenarios;
#[path = "gameplay/fanout/sight.rs"]
mod sight;
#[path = "gameplay/slots.rs"]
mod slots;
#[path = "gameplay/tick.rs"]
mod tick;
pub(crate) use fanout::observation::observation_period;
pub(crate) use slots::{Access, Slot};
pub use slots::{SlotInfo, SlotSetup};
#[path = "gameplay/relics/mod.rs"]
mod relics;
#[path = "gameplay/wildlife.rs"]
mod wildlife;
use commands::queue::{PendingCommand, QueuedCommand};
pub(crate) use deliver::session::{Session, Subscription};
use sight::Sight;
#[path = "gameplay/resources.rs"]
mod resources;
pub use resources::{PersistedDepletion, ResourceLifecycleError};
#[derive(Clone)]
pub struct GameplayService {
    pub(super) world: Arc<RwLock<GameWorld>>,
    pub(super) sessions: Arc<Mutex<BTreeMap<u64, Session>>>,
    pub(super) slots: Arc<[Slot]>,
    next_session: Arc<AtomicU64>,
    pub(super) world_id: u64,
    /// The world's width and height in tiles, which never change.
    size: (i32, i32),
    pub(crate) history: Arc<crate::gameplay_match::history::History>,
    pub(crate) telemetry: Arc<crate::gameplay_match::MatchTelemetry>,
    map_content_hash: Option<[u8; 32]>,
    map_metadata: Option<MapMetadata>,
    resource_journal: Arc<std::sync::Mutex<resources::Journal>>,
    resource_persistence: Option<Arc<resources::ResourcePersistence>>,
    fanout_probe: Arc<probe::FanoutProbe>,
    overlap: Arc<tick::Overlap>,
    preparation: preparation::Preparation,
    /// Set by the person's Pause: `run_ticks` stops stepping this match.
    pub(super) paused: Arc<std::sync::atomic::AtomicBool>,
    /// What the last tick spent where; read by `run_ticks`.
    probe: Arc<crate::gameplay_match::TickProbe>,
    council: Arc<council::Council>,
    recording: Arc<std::sync::Mutex<Option<crate::replay::Recorder>>>,
    /// Records the whole game, or plays a recorded one.
    pub(crate) tape: Arc<crate::replay::playback::Tape>,
    /// How fast the clock runs this match, percent of its own rate.
    pub(super) speed: Arc<std::sync::atomic::AtomicU32>,
    /// Each human session's latest admitted view: an input of the next tick.
    pub(super) human_views: Arc<std::sync::Mutex<BTreeMap<u64, aoe_simulation::HumanView>>>,
    /// Rust AI seats played inside the server (`AOE_AI_RUNTIME=rust`).
    pub(super) ai_seats: Arc<crate::gameplay_match::AiSeats>,
}
#[path = "gameplay/commands/pending_action.rs"]
mod pending_action;
use pending_action::PendingAction;
impl GameplayService {
    pub fn new(seed: Seed) -> Self {
        let (world, primary_unit_id) = GameWorld::default_with_village(seed);
        Self::from_world(world, primary_unit_id, None, None)
    }
    pub fn with_population(
        config: WorldConfig,
        count: u32,
        hotspot_count: u32,
        players: u16,
        extent_tiles: i32,
    ) -> Result<Self, GameWorldError> {
        let mut world = GameWorld::with_population_in_extent(
            config,
            count,
            hotspot_count,
            players,
            extent_tiles,
        )?;
        // Synthetic population workloads explicitly observe the whole world.
        world.set_fog_disabled(true);
        if !world.unit_exists(EntityId(0)) {
            return Err(GameWorldError::EntityIdExhausted);
        }
        Ok(Self::from_world(world, EntityId(0), None, None))
    }

    /// A prebuilt world for headless scale measurements; it has no map identity.
    pub fn from_scale_world(world: GameWorld, primary_unit_id: EntityId) -> Self {
        Self::from_world(world, primary_unit_id, None, None)
    }

    /// A prebuilt multi-player world with one seat per entry, for headless
    /// scale measurements of the per-slot fan-out.
    /// Each seat is `(player, primary unit, is a person)`.
    pub fn from_scale_world_slots(
        world: GameWorld,
        seats: impl IntoIterator<Item = (PlayerId, EntityId, bool)>,
    ) -> Self {
        let setups = seats
            .into_iter()
            .map(|(player, primary_unit_id, human)| SlotSetup {
                player,
                primary_unit_id,
                human,
            })
            .collect();
        Self::from_world_slots(world, setups, None, None)
    }

    /// Current tick and the number of units on the field.
    pub(crate) async fn tick_and_units(&self) -> (u64, usize) {
        let world = self.world.read().await;
        (world.tick().0, world.unit_count())
    }
    pub(crate) fn probe(&self) -> Arc<crate::gameplay_match::TickProbe> {
        self.probe.clone()
    }

    pub async fn navigation_cache_usage(&self) -> NavigationCacheUsage {
        self.world.read().await.navigation_cache_usage()
    }

    pub async fn subscribe(
        &self,
        session_id: u64,
        revision: u64,
        region: TileRect,
        unit_zoom: bool,
    ) {
        let subscription = Subscription {
            revision,
            region,
            unit_zoom,
        };
        self.show(session_id, subscription, false).await;
    }

    /// Points a session at a view. `whole` asks for a snapshot even where
    /// saying what changed would do. The next tick stands behind everyone who
    /// holds the world, so a camera never waits while holding it: it takes the
    /// world only if that is free at once, and else a tick has it and will
    /// show the view.
    async fn show(&self, session_id: u64, subscription: Subscription, whole: bool) {
        let Subscription {
            revision, region, ..
        } = subscription;
        if revision == 0
            || region.width() > MAX_SUBSCRIPTION_TILES
            || region.height() > MAX_SUBSCRIPTION_TILES
            || !region.valid(self.size.0, self.size.1)
        {
            self.send_to(
                session_id,
                GameplayServerMessage::Error {
                    code: 400,
                    message: "invalid gameplay subscription region or revision".to_owned(),
                },
            )
            .await;
            return;
        }
        // Admission precedes all view construction. Keep the session lock until
        // publication so concurrent requests cannot pass the same revision.
        let mut sessions = self.sessions.lock().await;
        // Never waited for: who holds the world may be waiting for the sessions.
        let world = self.world.try_read().ok();
        let Some(session) = sessions.get_mut(&session_id) else {
            return;
        };
        let now = Instant::now();
        while session
            .subscription_times
            .front()
            .is_some_and(|time| now.duration_since(*time) >= Duration::from_secs(1))
        {
            session.subscription_times.pop_front();
        }
        // The headless driver has a game clock and no wall-clock limit.
        let stepped = session.command_tick.is_some();
        if !stepped && session.subscription_times.len() >= 10 {
            let _ = session.sender.try_send(GameplayServerMessage::Error {
                code: 429,
                message: "subscription updates are rate limited".to_owned(),
            });
            return;
        }
        if session
            .asked
            .or(session.subscription)
            .is_some_and(|old| revision <= old.revision)
        {
            let _ = session.sender.try_send(GameplayServerMessage::Error {
                code: 409,
                message: "subscription revision is obsolete".to_owned(),
            });
            return;
        }
        // Admission bounds view construction to ten updates per second.
        (!stepped).then(|| session.subscription_times.push_back(now));
        if session.rust_ai {
            // A Rust seat reads observations built at its decision cadence:
            // no snapshot is built or queued for it, only the region kept.
            session.subscription = Some(subscription);
            session.subscription_tick = world.map(|world| world.tick());
            session.resource_revision = None;
            return;
        }
        if let Some(note) = self.tape.noted() {
            session.asked = Some(subscription);
            note.show(session);
            return;
        }
        // A client that lost its place is still lost when its camera moves on.
        let whole = whole || session.asked_whole;
        let later = !whole && self.left_to_tick(session);
        let Some(world) = world.filter(|_| !later) else {
            session.asked = Some(subscription);
            session.asked_whole = whole;
            self.person_sees(session_id, session, subscription);
            return;
        };
        session.asked = None;
        session.asked_whole = false;
        let moved = if whole {
            None
        } else {
            self.move_view(&world, session, subscription)
        };
        let view = moved.or_else(|| self.whole_view(&world, session, subscription));
        let Some(view) = view else {
            let sender = session.sender.clone();
            drop((sessions, world));
            let rejection = GameplayServerMessage::SubscriptionRejected {
                revision,
                code: 413,
            };
            let _ = sender.send(rejection).await;
            return;
        };
        // A camera move keeps the resource amounts. An explicit recovery
        // also repairs a lost resource baseline.
        if whole {
            session.resource_revision = None;
        }
        self.person_sees(session_id, session, subscription);
        let failed = !fanout::subscription::Delivery::offer(
            &mut session.subscription_delivery,
            &session.sender,
            view,
        );
        drop(sessions);
        drop(world);
        if failed {
            self.disconnect(session_id).await;
        }
    }

    /// Everything `subscription` shows at this tick, which the session holds
    /// from now on. `None`, with the session as it was, when more units are
    /// in view than a client may get.
    fn whole_view(
        &self,
        world: &GameWorld,
        session: &mut Session,
        subscription: Subscription,
    ) -> Option<fanout::subscription::View> {
        let Subscription {
            revision,
            region,
            unit_zoom,
        } = subscription;
        let sight = session.sight(world);
        let player = sight.player;
        let (mut units, remaining) = session.admitted(world, region)?;
        if session.rust_ai {
            units.extend(fanout::defence::contacts(
                world,
                player,
                region,
                &mut Vec::new(),
                remaining,
            ));
            units.sort_unstable_by_key(|unit| unit.id);
        }
        let players = economy::player(world, player)
            .into_iter()
            .map(|state| (state.player, state))
            .collect::<BTreeMap<_, _>>();
        let close = unit_zoom || session.ai;
        let limit = aoe_protocol::MAX_ECONOMY_BUILDINGS;
        // A camera that jumps asks for all of this at once.
        let computer = session.ai;
        let ((buildings, more_buildings), (scores, (units, queues))) =
            aoe_simulation::workers::join(
                units.len() >= 128 || self.slots.len() >= 8,
                || economy::first_buildings(world, sight, region, close, limit),
                || {
                    aoe_simulation::workers::join(
                        !computer && units.len() >= 128,
                        || (!computer).then(|| diplomacy::scores::Scores::new(world, &self.slots)),
                        || fanout::whole_units(world, player, &units),
                    )
                },
            );
        let snapshot = GameplayServerMessage::Snapshot {
            revision,
            tick: world.tick(),
            units: units.clone(),
            players: players.values().cloned().collect(),
            buildings: buildings.values().cloned().collect(),
        };
        session.alerts_sent = 0;
        let had_relics = session.resident_relics.is_some();
        session.resident_relics =
            relics::view(world, sight, revision, region, relics::markers(world));
        let animals = wildlife::animals(world, region, sight);
        let projectiles = wildlife::projectiles(world, region, sight);
        let projectile_message = GameplayServerMessage::Projectiles {
            revision,
            tick: world.tick(),
            projectiles: projectiles.clone(),
        };
        let fog_state = fog::state(world, sight, revision, region);
        session.resident_fog = Some(fog_state.clone());
        session.rebuild_buildings = more_buildings;
        session.subscription_tick = Some(world.tick());
        let fog = GameplayServerMessage::FogState(fog_state);
        let vision_revision = sight.revision(world);
        let wildlife = GameplayServerMessage::WildlifeState {
            revision,
            tick: world.tick(),
            animals: animals.clone(),
        };
        let initial_map = !session.ai
            && (session.subscription.is_none()
                || self.paused.load(std::sync::atomic::Ordering::Acquire));
        session.subscription = Some(subscription);
        session.resident = units.into();
        session.resident_players = players;
        session.resident_buildings = buildings;
        session.resident_animals = animals;
        session.resident_projectiles = projectiles;
        session.resident_move_queues = Arc::new(queues);
        session.vision_revision = Some(vision_revision);
        let land = world.land_control_seen(player, sight.all);
        let holding_message = economy::holdings::message(&land, revision, world.tick());
        session.resident_land = Some(land);
        // The fog goes before the animals and relics: it tells the client
        // whose view it remembers them for.
        let mut initial = vec![snapshot, fog, wildlife, projectile_message, holding_message];
        let had_diplomacy = session.resident_diplomacy.is_some();
        session.resident_diplomacy = diplomacy::view(
            world,
            &self.slots,
            player,
            revision,
            session.ai,
            scores.as_ref(),
        );
        if had_diplomacy || session.resident_diplomacy.is_some() {
            initial.push(diplomacy::replacement(
                player,
                revision,
                session.resident_diplomacy.as_ref(),
            ));
        }
        if initial_map {
            session.pending_minimap = None;
            initial.push(minimap::overview(world, sight));
        }
        if let Some(view) = session.resident_relics.clone() {
            initial.push(GameplayServerMessage::Relics(view));
        } else if had_relics {
            initial.push(GameplayServerMessage::Relics(aoe_protocol::RelicView {
                revision,
                ..aoe_protocol::RelicView::default()
            }));
        }
        if !session.resident_move_queues.is_empty() {
            initial.push(GameplayServerMessage::MoveQueues {
                revision,
                tick: world.tick(),
                queues: (*session.resident_move_queues).clone(),
            });
        }
        let pending = session.behind();
        let zones = session
            .office_zones
            .initial(world, player, session.ai, pending);
        Some(Box::new(initial.into_iter().chain(zones)))
    }

    /// What a person's camera shows is an input of the next tick. A
    /// spectator's changes nothing in the game.
    pub(crate) fn person_sees(&self, id: u64, session: &Session, seen: Subscription) {
        if session.ai || session.slot.is_none() {
            return;
        }
        let view = aoe_simulation::HumanView {
            player: session.eyes(),
            region: seen.region,
            unit_zoom: seen.unit_zoom,
        };
        self.human_views
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id, view);
    }

    pub async fn resync(&self, session_id: u64, revision: u64) {
        let region = self
            .sessions
            .lock()
            .await
            .get(&session_id)
            .and_then(|session| {
                session.asked.or(session.subscription).map(|subscription| {
                    (
                        subscription.revision,
                        subscription.region,
                        subscription.unit_zoom,
                    )
                })
            });
        if let Some((current_revision, region, unit_zoom)) = region {
            // A client that asks has lost its place: it gets a whole snapshot.
            let subscription = Subscription {
                revision: revision.max(current_revision + 1),
                region,
                unit_zoom,
            };
            self.show(session_id, subscription, true).await;
        } else {
            self.send_to(
                session_id,
                GameplayServerMessage::Error {
                    code: 400,
                    message: "subscribe before resync".to_owned(),
                },
            )
            .await;
        }
    }
}

impl Session {
    fn sight(&self, world: &GameWorld) -> Sight {
        Sight::of(world, self.viewer, self.everything)
    }

    fn room(count: usize) -> Option<usize> {
        MAX_SUBSCRIBED_UNITS.checked_sub(count)
    }

    /// The units in `region` and how many more fit, or `None` on overflow.
    fn admitted(
        &self,
        world: &GameWorld,
        region: TileRect,
    ) -> Option<(Vec<aoe_simulation::GameUnit>, usize)> {
        let units = economy::query_units(world, region, self.primary_unit_id, self.sight(world));
        let remaining = Self::room(units.len())?;
        Some((units, remaining))
    }
}

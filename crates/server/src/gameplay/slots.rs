//! Match seats: who may control which player, how a connection claims one, and
//! how a service is assembled with several of them.
use super::{GameplayService, Session, fog, resources};
use crate::gameplay_transport;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId};
use aoe_protocol::{GAMEPLAY_VERSION, GameplayServerMessage, MapMetadata, ResumeToken};
use aoe_simulation::GameWorld;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Mutex, RwLock, mpsc};

#[path = "slots/tests.rs"]
#[cfg(test)]
mod tests;

/// One seat of a match. Every slot owns exactly one player and is reachable
/// through its token; a human slot may also be taken by a plain Hello. Any
/// number of connections may sit in one slot and all of them play it.
pub(crate) struct Slot {
    pub(crate) player: PlayerId,
    pub(crate) primary_unit_id: EntityId,
    pub(crate) human: bool,
    pub(crate) token: ResumeToken,
    pub(crate) name: Option<String>,
}

/// A `JoinSlot` named a token no slot of this match owns.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownSlotToken;

/// What a connection asked for in its first message.
pub(crate) enum Access {
    /// `Hello`: resume with a token, or take a human slot (an unknown token
    /// counts as none: a page from before a restart simply plays again).
    Hello(Option<ResumeToken>),
    /// `JoinSlot`: exactly this slot or nothing.
    Join(ResumeToken),
    /// `Spectate`: no slot at all.
    Spectate,
    /// Authenticated spectator of a live match with human seats.
    AdminMap,
}

/// Slot layout of a new service: player, primary unit and whether a person
/// (rather than an AI process) is expected.
#[derive(Clone, Copy, Debug)]
pub struct SlotSetup {
    pub player: PlayerId,
    pub primary_unit_id: EntityId,
    pub human: bool,
}

/// What a match creator learns about each slot.
#[derive(Clone, Copy, Debug)]
pub struct SlotInfo {
    pub player: PlayerId,
    pub primary_unit_id: EntityId,
    pub human: bool,
    pub token: ResumeToken,
}

impl GameplayService {
    pub(crate) fn from_world(
        world: GameWorld,
        primary_unit_id: EntityId,
        map_content_hash: Option<[u8; 32]>,
        map_metadata: Option<MapMetadata>,
    ) -> Self {
        let player = fog::viewer(&world, primary_unit_id);
        Self::from_world_slots(
            world,
            vec![SlotSetup {
                player,
                primary_unit_id,
                human: true,
            }],
            map_content_hash,
            map_metadata,
        )
    }

    /// Hosts one match seat per entry; Tokens are issued here and never derived from a counter
    /// a client could guess.
    pub(crate) fn from_world_slots(
        world: GameWorld,
        setups: Vec<SlotSetup>,
        map_content_hash: Option<[u8; 32]>,
        map_metadata: Option<MapMetadata>,
    ) -> Self {
        Self::from_named_world_slots(
            world,
            setups,
            map_content_hash,
            map_metadata,
            BTreeMap::new(),
        )
    }

    pub(crate) fn from_named_world_slots(
        world: GameWorld,
        setups: Vec<SlotSetup>,
        map_content_hash: Option<[u8; 32]>,
        map_metadata: Option<MapMetadata>,
        names: BTreeMap<PlayerId, String>,
    ) -> Self {
        Self::from_named_world_slots_with_history(
            world,
            setups,
            map_content_hash,
            map_metadata,
            names,
            None,
        )
    }

    pub(crate) fn from_named_world_slots_with_history(
        mut world: GameWorld,
        setups: Vec<SlotSetup>,
        map_content_hash: Option<[u8; 32]>,
        map_metadata: Option<MapMetadata>,
        names: BTreeMap<PlayerId, String>,
        checkpoint: Option<(
            crate::gameplay_match::history::SavedHistory,
            Option<Arc<tempfile::TempDir>>,
        )>,
    ) -> Self {
        let primary_unit_id = setups.first().map_or(EntityId(0), |s| s.primary_unit_id);
        // A fresh world built at the default rate steps at the rate the
        // server paces it. A demo that chose its own clock keeps it, and a
        // resumed world was given its rate before its save was restored.
        if world.tick().0 == 0 && world.config().tick_hz == aoe_core::DEFAULT_SIMULATION_HZ {
            world.set_tick_hz(crate::Config::sim_hz_from_env());
        }
        if crate::Config::fog_disabled_from_env() {
            world.set_fog_disabled(true);
        }
        if crate::Config::fog_showcase_from_env() {
            fog::showcase_enemies(&mut world, primary_unit_id);
        }
        let world_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let humans: Vec<PlayerId> = setups
            .iter()
            .filter(|setup| setup.human)
            .map(|setup| setup.player)
            .collect();
        world.set_human_seats(&humans);
        let ai_seats: Vec<_> = setups
            .iter()
            .filter(|seat| !seat.human)
            .map(|seat| seat.player)
            .collect();
        world.set_diplomacy_ai_seats(&ai_seats);
        if world.tick().0 == 0 && checkpoint.is_none() {
            world.seat_start_stewards();
        }
        let mut names =
            crate::gameplay_match::unique_names(setups.iter().map(|setup| setup.player), names);
        let slots = setups
            .into_iter()
            .zip(1..)
            .map(|(setup, counter)| Slot {
                player: setup.player,
                primary_unit_id: setup.primary_unit_id,
                human: setup.human,
                token: gameplay_transport::make_token(world_id, counter),
                name: names.remove(&setup.player),
            })
            .collect();
        let probe = Arc::new(crate::gameplay_match::TickProbe::default());
        world.set_planning_probe(probe.clone());
        if let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() {
            generator.set_navigation_probe(probe.clone());
        }
        let history = Arc::new(match checkpoint {
            Some((saved, directory)) => {
                crate::gameplay_match::history::History::restored(&mut world, saved, directory)
            }
            None => crate::gameplay_match::history::History::new(&mut world),
        });
        let config = world.config();
        let world = Arc::new(RwLock::new(world));
        super::probe::track(&world);
        Self {
            world,
            sessions: Arc::new(Mutex::new(BTreeMap::new())),
            slots,
            next_session: Arc::new(AtomicU64::new(1)),
            world_id,
            size: (config.width_tiles, config.height_tiles),
            history,
            telemetry: Arc::default(),
            map_content_hash,
            map_metadata,
            resource_persistence: None,
            probe,
            resource_journal: Arc::new(std::sync::Mutex::new(resources::Journal::default())),
            fanout_probe: Arc::default(),
            human_views: Arc::default(),
            headless: false,
            ai_seats: Arc::default(),
            overlap: Arc::default(),
            preparation: Default::default(),
            paused: Arc::default(),
            council: Arc::default(),
            recording: Arc::default(),
            tape: Arc::default(),
            speed: Arc::new(std::sync::atomic::AtomicU32::new(100)),
        }
    }

    /// Content hash of the map this match plays on.
    pub(crate) fn map_hash(&self) -> Option<[u8; 32]> {
        self.map_content_hash
    }

    /// The seats of this service with their tokens, for the match creator.
    pub async fn slot_infos(&self) -> Vec<SlotInfo> {
        self.slots
            .iter()
            .map(|slot| SlotInfo {
                player: slot.player,
                primary_unit_id: slot.primary_unit_id,
                human: slot.human,
                token: slot.token,
            })
            .collect()
    }

    /// Villages of this match whose starting kit was only partly placed.
    pub(crate) fn partial_starting_kits(&self) -> u64 {
        self.world
            .try_read()
            .map_or(0, |world| world.partial_starting_kits())
    }

    /// Where a slot's primary unit stands, as a tile (0,0 if it is gone).
    pub(crate) fn start_tile(&self, unit: EntityId) -> (i32, i32) {
        self.world
            .try_read()
            .ok()
            .and_then(|world| world.unit(unit))
            .map_or((0, 0), |unit| {
                let tile = unit.position.tile_floor();
                (tile.x, tile.y)
            })
    }

    pub async fn register(
        &self,
        requested_token: Option<ResumeToken>,
        sender: mpsc::Sender<GameplayServerMessage>,
    ) -> (u64, GameplayServerMessage) {
        self.register_access(Access::Hello(requested_token), sender)
            .await
            .expect("registration requires a human seat or a valid slot token")
    }

    /// Authenticates for exactly one slot; an unknown token is refused.
    pub async fn join_slot(
        &self,
        token: ResumeToken,
        sender: mpsc::Sender<GameplayServerMessage>,
    ) -> Result<(u64, GameplayServerMessage), UnknownSlotToken> {
        self.register_access(Access::Join(token), sender).await
    }

    pub(crate) async fn register_access(
        &self,
        access: Access,
        sender: mpsc::Sender<GameplayServerMessage>,
    ) -> Result<(u64, GameplayServerMessage), UnknownSlotToken> {
        // Nobody plays in a recorded game: a seat's camera would change it.
        if self.playback().is_some() && !matches!(access, Access::Spectate) {
            return Err(UnknownSlotToken);
        }
        let config = self.world.read().await.config();
        let mut sessions = self.sessions.lock().await;
        let by_token = |token: ResumeToken| {
            let mut slots = self.slots.iter();
            slots.position(|slot| gameplay_transport::same_token(slot.token, token))
        };
        let slot_index = match access {
            Access::Spectate | Access::AdminMap => None,
            Access::Join(token) => Some(by_token(token).ok_or(UnknownSlotToken)?),
            Access::Hello(token) => token
                .and_then(by_token)
                .or_else(|| {
                    // Prefer a human seat nobody sits in, then any human seat.
                    let human = |slot: &&Slot| slot.human;
                    let free = |index: usize| sessions.values().all(|s| s.slot != Some(index));
                    let humans = || self.slots.iter().enumerate().filter(|(_, s)| human(s));
                    humans()
                        .find(|(index, _)| free(*index))
                        .or_else(|| humans().next())
                        .map(|(index, _)| index)
                })
                .map(Some)
                .ok_or(UnknownSlotToken)?,
        };
        let session_id = self.next_session.fetch_add(1, Ordering::Relaxed);
        // A spectator starts with the first seat's player, and gets a token
        // that opens nothing.
        let slot = self
            .slots
            .get(slot_index.unwrap_or(0))
            .ok_or(UnknownSlotToken)?;
        let (viewer, primary) = (slot.player, slot.primary_unit_id);
        let ai = slot_index.is_some() && !slot.human;
        let token = match slot_index {
            Some(_) => slot.token,
            None => gameplay_transport::make_token(self.world_id, session_id),
        };
        sessions.insert(
            session_id,
            Session {
                slot: slot_index,
                admin_map: matches!(access, Access::AdminMap),
                viewer,
                everything: slot_index.is_none(),
                primary_unit_id: primary,
                ai,
                sender,
                subscription_delivery: None,
                asked: None,
                asked_whole: false,
                subscription: None,
                subscription_tick: None,
                last_sequence: None,
                acknowledgements: VecDeque::new(),
                pending_acks: VecDeque::new(),
                command_tokens: aoe_protocol::HUMAN_COMMAND_BURST as f64,
                last_command_refill: Instant::now(),
                subscription_times: VecDeque::new(),
                pending: VecDeque::new(),
                resident: Default::default(),
                resident_fog: None,
                ai_fog_tick: None,
                rebuild_buildings: true,
                resource_revision: None,
                resident_players: BTreeMap::new(),
                resident_buildings: BTreeMap::new(),
                resident_animals: Vec::new(),
                resident_relics: None,
                alerts_sent: 0,
                resident_diplomacy: None,
                resident_camps: None,
                resident_armies: Default::default(),
                resident_projectiles: Vec::new(),
                resident_move_queues: Default::default(),
                pending_minimap: None,
                resident_land: None,
                office_zones: Default::default(),
                vision_revision: None,
                resource_vision_revision: None,
                rust_ai: false,
                observation_period: 1,
                command_tick: None,
                resident_resources: Default::default(),
            },
        );
        let welcome = GameplayServerMessage::Welcome {
            version: GAMEPLAY_VERSION,
            world_id: self.world_id,
            map_content_hash: self.map_content_hash,
            map_metadata: self.map_metadata,
            width_tiles: config.width_tiles,
            height_tiles: config.height_tiles,
            coordinate_precision: FIXED_SUBUNITS_PER_TILE as u16,
            tick_hz: config.tick_hz,
            primary_unit_id: primary,
            resume_token: token,
        };
        Ok((session_id, welcome))
    }
}

#[cfg(test)]
pub(super) fn total_pending(sessions: &BTreeMap<u64, Session>) -> usize {
    sessions.values().map(|session| session.pending.len()).sum()
}

impl GameplayService {
    pub(crate) fn spectator_access(&self, admin: bool) -> Option<Access> {
        if self.open_to_all() {
            Some(Access::Spectate)
        } else if !admin {
            None
        } else if self.headless {
            Some(Access::Spectate)
        } else {
            Some(Access::AdminMap)
        }
    }

    /// The next tick uses the same admitted rectangle as delivery. An admin
    /// looking through a seat no longer has the fog-free map open.
    pub(crate) fn person_sees(&self, id: u64, session: &Session) {
        // Exact playback supplies its own views. A game among computers
        // has no player's view, so a spectator can wake the admitted area.
        let spectator = session.slot.is_none() && !session.admin_map;
        if session.ai
            || (spectator
                && (self.playback().is_some() || self.slots.iter().any(|slot| slot.human)))
        {
            return;
        }
        let mut views = self.human_views.lock().unwrap_or_else(|e| e.into_inner());
        // A pending admin request may still fail the unit limit, including
        // when a previously fogged rectangle is reopened without fog.
        let seen = if spectator {
            session.subscription.filter(|view| view.unit_zoom)
        } else if session.admin_map {
            session.subscription.filter(|_| session.everything)
        } else {
            session.asked.or(session.subscription)
        };
        let Some(seen) = seen else {
            views.remove(&id);
            return;
        };
        let view = aoe_simulation::HumanView {
            player: session.eyes(),
            region: seen.region,
            unit_zoom: seen.unit_zoom,
        };
        views.insert(id, view);
    }
}

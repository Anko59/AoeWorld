//! One connected client's state: its slot, view subscription, command
//! budget and the baselines its deltas are diffed against.
use super::super::commands::queue::QueuedCommand;
use super::super::fanout;
use aoe_core::{EntityId, PlayerId, Tick, TileRect};
use aoe_protocol::GameplayServerMessage;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;

pub(crate) struct Session {
    /// Match slot index; `None` for a spectator, who holds no seat. Sessions
    /// sharing a slot retain their own order sequences and rate limits.
    pub(crate) slot: Option<usize>,
    /// Only a live admin map can watch terrain without holding a seat.
    pub(crate) admin_map: bool,
    /// Whose fog-filtered view this session receives: its slot's player.
    pub(crate) viewer: PlayerId,
    /// This session alone sees the whole live world, without fog.
    pub(crate) everything: bool,
    /// The slot's Welcome identity for view queries.
    pub(crate) primary_unit_id: EntityId,
    /// AI slots get a higher order budget and quiet idle ticks.
    pub(crate) ai: bool,
    pub(crate) rust_ai: bool,
    pub(crate) observation_period: u64,
    pub(crate) sender: mpsc::Sender<GameplayServerMessage>,
    pub(crate) subscription_delivery: Option<fanout::subscription::Delivery>,
    pub(crate) subscription: Option<Subscription>,
    /// The newest camera asked for while the client was still taking an
    /// earlier view, or while a tick had the world: the first tick the client
    /// can take answers it.
    pub(crate) asked: Option<Subscription>,
    /// The client lost its place: the answer to `asked` is a snapshot.
    pub(crate) asked_whole: bool,
    /// World tick covered by the latest subscription's retained snapshot.
    pub(crate) subscription_tick: Option<Tick>,
    pub(crate) last_sequence: Option<u64>,
    pub(crate) acknowledgements: VecDeque<u64>,
    /// Acks (one-shot verdicts) waiting for room in the outgoing queue.
    pub(crate) pending_acks: VecDeque<GameplayServerMessage>,
    pub(crate) command_tokens: f64,
    pub(crate) last_command_refill: Instant,
    pub(crate) subscription_times: VecDeque<Instant>,
    pub(in crate::gameplay) pending: VecDeque<QueuedCommand>,
    pub(in crate::gameplay) resident: super::Resident,
    pub(crate) resource_revision: Option<u64>,
    pub(crate) resident_players: BTreeMap<aoe_core::PlayerId, aoe_protocol::GameplayPlayerState>,
    pub(crate) resident_buildings: BTreeMap<EntityId, aoe_protocol::GameplayBuildingState>,
    pub(crate) resident_relics: Option<aoe_protocol::RelicView>,
    /// The newest hierarchy alert id this client holds; a new subscription starts again.
    pub(crate) alerts_sent: u64,
    pub(crate) resident_diplomacy: Option<aoe_protocol::DiplomacyView>,
    pub(crate) resident_camps: Option<Arc<aoe_core::Camps>>,
    pub(crate) resident_armies: aoe_core::ArmyReports,
    pub(crate) resident_animals: Vec<aoe_protocol::AnimalState>,
    pub(crate) resident_projectiles: Vec<aoe_protocol::ProjectileState>,
    pub(crate) pending_minimap: Option<GameplayServerMessage>,
    pub(crate) resident_land: Option<Arc<aoe_simulation::LandControl>>,
    pub(in crate::gameplay) office_zones: super::office_zones::Delivery,
    pub(crate) resident_move_queues: std::sync::Arc<Vec<aoe_protocol::MoveQueue>>,
    pub(crate) vision_revision: Option<u64>,
    /// The fog view the client holds; an unchanged rebuild is not resent.
    pub(crate) resident_fog: Option<aoe_protocol::FogState>,
    /// Rust seats consume whole observations and need only the last send tick.
    pub(in crate::gameplay) ai_fog_tick: Option<Tick>,
    /// Set when the building baseline can no longer be advanced by change
    /// lists alone (a new point of view, fog switched).
    pub(crate) rebuild_buildings: bool,
    pub(crate) resource_vision_revision: Option<u64>,
    /// Set for a seat on the headless driver: its order budget refills by game
    /// ticks (the last one it was refilled on), not by the wall clock.
    pub(crate) command_tick: Option<u64>,
    pub(crate) resident_resources: Arc<Vec<aoe_protocol::ResourceAmount>>,
}

impl Session {
    pub(in crate::gameplay) fn met_count(&self) -> usize {
        self.resident_diplomacy.as_ref().map_or(0, |v| v.met.len())
    }

    /// The client still has an earlier view to take.
    pub(in crate::gameplay) fn behind(&self) -> bool {
        let delivery = self.subscription_delivery.as_ref();
        delivery.is_some_and(|delivery| delivery.pending())
    }

    /// Whose sight its camera has, for the simulation.
    pub(in crate::gameplay) fn eyes(&self) -> PlayerId {
        if self.everything {
            aoe_simulation::HumanView::SEES_ALL
        } else {
            self.viewer
        }
    }

    /// Shows the whole live world, or this session's own view again.
    pub(crate) fn see_everything(&mut self, on: bool) {
        if self.everything != on {
            self.everything = on;
            self.start_anew();
        }
    }
    /// Shows the world of another player (a spectator only).
    pub(crate) fn watch(&mut self, player: PlayerId, primary: EntityId) {
        if self.viewer != player {
            (self.viewer, self.primary_unit_id) = (player, primary);
            self.resident_diplomacy = None;
            self.office_zones.start_anew();
            self.start_anew();
        }
    }
    /// The next view starts from nothing. No tick may correct the view this
    /// session holds: what only leaves its sight would look destroyed. That
    /// camera now counts as asked for, so the next tick answers it whole,
    /// unless the client asks for another first.
    fn start_anew(&mut self) {
        let held = self.subscription.take();
        self.asked = self.asked.or(held);
        self.pending_minimap = None;
        self.rebuild_buildings = true;
        self.vision_revision = None;
        self.resource_revision = None;
        self.resource_vision_revision = None;
        self.resident_resources = Arc::default();
        self.resident_land = None;
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Subscription {
    pub(crate) revision: u64,
    pub(crate) region: TileRect,
    pub(crate) unit_zoom: bool,
}

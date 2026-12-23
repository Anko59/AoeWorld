use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect, WorldPosition};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{SeqAccess, Visitor},
};
use std::{fmt, marker::PhantomData};

#[path = "gameplay/diplomacy/alerts.rs"]
mod alerts;
pub use alerts::{
    ALERT_DEBOUNCE_SECONDS, AlertKind, AlertPlace, AlertRole, AlertUrgency, HierarchyAlert,
    MAX_ALERT_TEXT_BYTES, MAX_HIERARCHY_ALERTS,
};
mod automation;
mod diplomacy;
pub use diplomacy::*;
mod garrison;
mod heroes;
#[cfg(feature = "server-repair")]
mod sanitize;
mod validation;
pub use aoe_core::{CombatStance, Formation};
pub use garrison::{
    GOVERNOR_TOWNS, GarrisonUnitState, GovernorIntent, GovernorReport, StewardReport, StewardWait,
    VassalEffects, VassalJob, VassalJobs, VassalReport,
};
pub use heroes::{
    AbbotIntent, AbbotStatus, FieldHero, HeroCard, MAX_ABBOT_CREW, MAX_FIELD_HEROES,
    MAX_RANGER_CREW, RangerIntent, RangerStatus, limited_heroes,
};
#[cfg(feature = "server-repair")]
pub use sanitize::sanitize_server;
use validation::validate_server;
#[cfg(feature = "server-repair")]
pub use validation::{Violation, server_violations};
pub(crate) mod economy;
mod fog;
mod projectiles;
mod queues;
mod relics;
pub use relics::*;
mod rally;
pub use queues::MoveQueue;
mod resources;
pub use rally::{RallyPoint, RallyTarget};
mod wildlife;
pub use economy::*;
pub use fog::{FogDelta, FogError, FogState};
pub use projectiles::{ProjectileKind, ProjectileState};
pub use resources::{MAX_RESOURCE_CACHE, MAX_RESOURCE_CHANGES, ResourceAmount, ResourceState};
pub use wildlife::*;

pub const VERSION: u16 = 64;
pub const MAX_OFFICE_ZONE_CHUNKS: usize = 64;
/// Coordinates in 32-tile chunks, then one row of x bits per local y.
pub type OfficeZoneChunk = (TileCoord, [u32; 32]);
/// One gameplay frame: room for 65,536 units alongside bounded buildings,
/// training queues and other view state. This is a memory guard, not housing.
pub const MAX_MESSAGE: usize = 16 * 1_048_576;
pub const MAX_SUBSCRIPTION_TILES: i32 = 512;
pub const MAX_SUBSCRIBED_UNITS: usize = 65_536;
pub const MAX_PENDING_COMMANDS_PER_CONNECTION: usize = 2_048;
/// Human command token-bucket burst, including rally and training orders. It
/// covers a row of shift-placed buildings (one order each) at 70k-unit scale.
pub const HUMAN_COMMAND_BURST: usize = 1_024;
pub const MAX_PENDING_COMMANDS_GLOBAL: usize = 16_384;
pub const MAX_ACK_HISTORY: usize = 64;

#[derive(Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResumeToken(pub [u8; 24]);

/// A token is a seat's credential: no log, error or panic may print it.
impl fmt::Debug for ResumeToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ResumeToken(..)")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct UnitState {
    pub id: EntityId,
    pub player: PlayerId,
    pub position: WorldPosition,
    pub moving: bool,
    pub planning: bool,
    pub facing: u8,
    pub kind: UnitKind,
    pub task: UnitTask,
    pub carried: Option<CarriedResource>,
    /// Assigned resource from the authoritative job, independent of carried load.
    pub gathering: Option<ResourceKind>,
    pub hp: u16,
    pub max_hp: u16,
    /// The unit or building this unit is attacking or walking to attack.
    pub attack_target: Option<EntityId>,
    pub last_hit: Option<HitState>,
    /// Authoritative start of death; retained through corpse decay.
    pub death_tick: Option<Tick>,
    /// Hunting or carcass job, independent of military attack orders.
    pub hunt_target: Option<EntityId>,
    pub death_hunt: Option<AnimalKind>,
    /// Authoritative cavalry exploration toggle.
    pub auto_scout: bool,
    /// Whether the server lets this unit explore: cavalry by kind or DAT class.
    pub can_auto_scout: bool,
    /// Public identity of a promoted squad officer, including its corpse.
    pub sergeant: bool,
    pub cargo_count: u8,
    /// Owner-only home of a living General.
    pub home_castle: Option<EntityId>,
    /// Owner-only ID of the Steward currently managing this villager.
    pub managed_by: Option<EntityId>,
    /// Owner-only posture; foreign records use the default.
    pub stance: CombatStance,
    /// Owner-only General controlling this soldier.
    pub commanded_by: Option<EntityId>,
    /// Owner-only army summary for a living General.
    pub general: Option<GeneralStatus>,
    /// Authority clock for a native action whose timing is visible in play.
    pub native_action: Option<NativeAction>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum NativeAction {
    TrebuchetTransform(Tick),
    AttackStarted(Tick),
}

impl UnitState {
    pub fn for_viewer(mut self, viewer: PlayerId) -> Self {
        if self.player != viewer {
            self.home_castle = None;
            self.managed_by = None;
            self.commanded_by = None;
            self.general = None;
            self.stance = CombatStance::Aggressive;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GeneralState {
    Idle,
    Marching,
    Fighting,
    Retreating,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GeneralStatus {
    pub army_size: u16,
    pub state: GeneralState,
    /// The Train button is active: the General is buying recruits.
    pub training: bool,
    /// Recruits queued in production buildings but not yet in the army.
    pub queued: u16,
    /// Unit-mix sliders, 0..=100 per role (infantry, archers, cavalry, siege, scouts).
    pub mix: [u8; 5],
    /// Soldiers of each role in the army.
    pub counts: [u16; 5],
    pub squads: [Option<SquadStatus>; 10],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SquadKind {
    Infantry,
    Archers,
    Cavalry,
    Siege,
}

impl SquadKind {
    pub const fn capacity(self) -> u8 {
        [20, 15, 10, 5][self as usize]
    }
    pub const fn for_unit(kind: UnitKind) -> Option<Self> {
        use UnitKind::*;
        Some(match kind {
            Militia | ManAtArms | LongSwordsman | Spearman | Pikeman | TwoHandedSwordsman
            | Champion | Halberdier => Self::Infantry,
            Archer | Crossbowman | Arbalester | Skirmisher | EliteSkirmisher | HandCannoneer
            | CavalryArcher | HeavyCavalryArcher => Self::Archers,
            Knight | Cavalier | Paladin | Scout | LightCavalry | Hussar | CamelRider
            | HeavyCamelRider => Self::Cavalry,
            Mangonel | Onager | SiegeOnager | BatteringRam | CappedRam | SiegeRam | Scorpion
            | HeavyScorpion | BombardCannon | Trebuchet | TrebuchetUnpacked | Petard => Self::Siege,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SquadStatus {
    pub leader: EntityId,
    pub kind: SquadKind,
    pub size: u8,
    pub state: GeneralState,
}

mod commands;
pub use commands::{
    AbbotCommand, ClientMessage, GeneralCommand, GovernorCommand, MAX_TRAIN_BATCH, RangerCommand,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CommandResult {
    Accepted,
    /// The client could not send this order because its transport disconnected.
    RejectedDisconnected,
    RejectedUnknownEntity,
    RejectedSequence,
    RejectedRateLimited,
    RejectedQueueFull,
    RejectedInvalidDestination,
    RejectedUnreachable,
    RejectedPathBudgetExceeded,
    RejectedNotOwner,
    RejectedWrongUnitKind,
    RejectedInvalidResource,
    RejectedInsufficientFood,
    RejectedTrainingQueueFull,
    RejectedResourceUnavailable,
    /// The attack target is unknown, already dead, or the sender's own.
    RejectedInvalidTarget,
    RejectedInsufficientResources,
    RejectedNotBuildable,
    RejectedRequirementMissing,
    RejectedInvalidPlacement,
    RejectedUnderConstruction,
    RejectedAlreadyComplete,
    RejectedFarmUnavailable,
    RejectedNotResearchable,
    RejectedAlreadyResearched,
    RejectedResearchBusy,
    RejectedTechRequirement,
    RejectedRequiresFeudalAge,
    /// Trading needs a completed Market owned by the player.
    RejectedNoMarket,
    /// A world-wide capacity (buildings, building ground, workers, hunters,
    /// changed resources) is reached; the order is valid and the queue is not
    /// involved. Appended so earlier discriminants keep their wire value.
    RejectedWorldLimit,
    /// The order's unit group is empty, repeats a unit or exceeds
    /// `MAX_BUILD_GROUP`, or a worker cannot hold another queued order.
    RejectedOrderTooLarge,
    /// At least one building footprint tile has never been explored by its owner.
    RejectedUnexploredPlacement,
    RejectedRequiresCastleAge,
    RejectedGarrisonFull,
    RejectedStewardExists,
    RejectedStewardLeash,
    RejectedStewardHome,
    RejectedRequiresImperialAge,
    /// Housing space is exhausted. Appended to preserve existing wire values.
    RejectedPopulationCap,
    /// The Steward's weights, cap or training switch are outside their ranges.
    RejectedInvalidStewardSettings,
    /// The province already has a Governor, seated or in training.
    RejectedGovernorExists,
    /// The player already holds, or is training, a council seat of this role.
    RejectedCouncillorExists,
}

/// Immutable physical properties of the active geographic map. The package
/// itself remains available through bounded HTTP chunk requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MapMetadata {
    pub tile_size_meters: u8,
    pub compression_numerator: u32,
    pub compression_denominator: u32,
    pub terrain_schema_version: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    Welcome {
        version: u16,
        world_id: u64,
        map_content_hash: Option<[u8; 32]>,
        map_metadata: Option<MapMetadata>,
        width_tiles: i32,
        height_tiles: i32,
        coordinate_precision: u16,
        tick_hz: u32,
        primary_unit_id: EntityId,
        resume_token: ResumeToken,
    },
    Snapshot {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "bounded_vec")]
        units: Vec<UnitState>,
        #[serde(deserialize_with = "economy::bounded_players")]
        players: Vec<GameplayPlayerState>,
        #[serde(deserialize_with = "economy::bounded_buildings")]
        buildings: Vec<GameplayBuildingState>,
    },
    Tick {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "bounded_vec")]
        changed_units: Vec<UnitState>,
        #[serde(deserialize_with = "bounded_vec")]
        removals: Vec<EntityId>,
        #[serde(deserialize_with = "economy::bounded_players")]
        changed_players: Vec<GameplayPlayerState>,
        #[serde(deserialize_with = "economy::bounded_buildings")]
        changed_buildings: Vec<GameplayBuildingState>,
        #[serde(deserialize_with = "economy::bounded_building_removals")]
        building_removals: Vec<EntityId>,
    },
    CommandAck {
        sequence: u64,
        result: CommandResult,
        applied_tick: Tick,
    },
    WorldReset {
        world_id: u64,
    },
    ResourceState(ResourceState),
    Error {
        code: u16,
        message: String,
    },
    WildlifeState {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "wildlife::bounded_animals")]
        animals: Vec<AnimalState>,
    },
    /// Appended variant: complete player view for one bounded subscription,
    /// sent when the client holds none for it: on subscribe and resync, and
    /// when fog is switched on or off.
    FogState(FogState),
    Projectiles {
        revision: u64,
        tick: Tick,
        /// Every visible shot in flight; a frame's size bounds the list.
        projectiles: Vec<ProjectileState>,
    },
    /// Complete queued-movement marker set for the current subscription.
    MoveQueues {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "bounded_vec")]
        queues: Vec<MoveQueue>,
    },
    /// Independent low-rate, viewer-authorized ownership geometry. `cell` is the
    /// side in tiles of the grid the spans lie on: 1 is exact. Land too wide for
    /// the span bound is sent on a coarser grid, each span `cell` rows tall from
    /// its `y`, never with rows left out.
    Holdings {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "economy::bounded_holdings")]
        shapes: Vec<HoldingSpan>,
        cell: u8,
    },
    /// One part of an owner-only walking zone, ordered on the match socket.
    /// A start replaces any unfinished transfer. An empty start and end removes it.
    OfficeZone {
        office: EntityId,
        vassal: bool,
        start: bool,
        complete: bool,
        #[serde(deserialize_with = "economy::bounded_office_zone")]
        chunks: Vec<OfficeZoneChunk>,
    },
    /// A refused or overflowing subscription, scoped to its request.
    SubscriptionRejected {
        revision: u64,
        code: u16,
    },
    Relics(RelicView),
    Diplomacy(DiplomacyView),
    /// Owner-only: the player's newest hierarchy alerts, oldest first. Each is sent once
    /// with the ids above the last the client holds (all of them on a new subscription).
    HierarchyAlerts {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "alerts::bounded_alerts")]
        alerts: Vec<HierarchyAlert>,
    },
    /// Full world replacement: sorted (256-square raster cell, player, count), one per owner.
    Minimap {
        #[serde(deserialize_with = "bounded_vec")]
        units: Vec<(u16, PlayerId, u32)>,
        #[serde(deserialize_with = "bounded_vec")]
        buildings: Vec<(u16, PlayerId, u32)>,
        /// Visible foreign men, soldiers apart from civilians: cell, player, commonest kind, men.
        #[serde(deserialize_with = "bounded_vec")]
        forces: Vec<(u16, PlayerId, UnitKind, u32)>,
    },
    /// Appended variant: what changed in the fog view the client holds for its
    /// subscription since the last fog message it was sent.
    FogDelta(FogDelta),
    /// Appended variant: the camera moved. `entered` came into view, `left`
    /// went out of it, the rest of the revision before stays as it is. Fog,
    /// wildlife, projectiles and relics follow as after a `Snapshot`. Both are
    /// empty when a client that fell behind has caught up.
    ViewMoved {
        revision: u64,
        tick: Tick,
        #[serde(deserialize_with = "bounded_vec")]
        entered: Vec<UnitState>,
        #[serde(deserialize_with = "bounded_vec")]
        left: Vec<EntityId>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("message exceeds {MAX_MESSAGE} bytes")]
    TooLarge,
    #[error("collection exceeds {MAX_SUBSCRIBED_UNITS} units")]
    TooManyUnits,
    #[error("invalid bounded resource state")]
    InvalidResourceState,
    #[error("invalid bounded economy state")]
    InvalidEconomyState,
    #[error("invalid postcard message: {0}")]
    Invalid(#[from] postcard::Error),
}

fn check_size(bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MAX_MESSAGE {
        Err(Error::TooLarge)
    } else {
        Ok(())
    }
}

fn bounded_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Bounded<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Bounded<T> {
        type Value = Vec<T>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            write!(formatter, "at most {MAX_SUBSCRIBED_UNITS} units")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
            if sequence
                .size_hint()
                .is_some_and(|size| size > MAX_SUBSCRIBED_UNITS)
            {
                return Err(serde::de::Error::custom("unit collection exceeds limit"));
            }
            let mut entries = Vec::new();
            while entries.len() < MAX_SUBSCRIBED_UNITS {
                match sequence.next_element()? {
                    Some(item) => entries.push(item),
                    None => return Ok(entries),
                }
            }
            if sequence.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("unit collection exceeds limit"));
            }
            Ok(entries)
        }
    }
    deserializer.deserialize_seq(Bounded(PhantomData))
}

pub fn encode_client(message: &ClientMessage) -> Result<Vec<u8>, Error> {
    commands::validate(message)?;
    wildlife::validate_client(message)?;
    let bytes = postcard::to_allocvec(message)?;
    check_size(&bytes)?;
    Ok(bytes)
}

pub fn decode_client(bytes: &[u8]) -> Result<ClientMessage, Error> {
    check_size(bytes)?;
    let message = postcard::from_bytes(bytes)?;
    commands::validate(&message)?;
    wildlife::validate_client(&message)?;
    Ok(message)
}

pub fn encode_server(message: &ServerMessage) -> Result<Vec<u8>, Error> {
    validate_server(message)?;
    let bytes = postcard::to_allocvec(message)?;
    check_size(&bytes)?;
    Ok(bytes)
}

pub fn decode_server(bytes: &[u8]) -> Result<ServerMessage, Error> {
    check_size(bytes)?;
    let message = postcard::from_bytes(bytes)?;
    validate_server(&message)?;
    Ok(message)
}

#[cfg(test)]
mod tests;

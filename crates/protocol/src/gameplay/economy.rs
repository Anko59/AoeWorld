//! Current village wire state; independent of simulation storage.
use aoe_core::{EntityId, PlayerId, TileRect};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{SeqAccess, Visitor},
};
use std::fmt;
#[path = "economy/bounds.rs"]
mod bounds;
#[path = "economy/census.rs"]
mod census;
pub(super) use bounds::*;
#[path = "economy/rules.rs"]
mod rules;
pub(crate) use rules::{building_rule, player_rule, unit_rule};

/// A human player and up to 500 in-process AI opponents.
pub const MAX_ECONOMY_PLAYERS: usize = 501;
/// Buildings one message may carry. Larger own/remembered or fog-disabled
/// views are synchronized over several deliveries, within the same frame cap.
pub const MAX_ECONOMY_BUILDINGS: usize = 16_384;
/// A complete retained view may span messages, all seats at 8,192 each.
pub const MAX_RETAINED_BUILDINGS: usize = MAX_ECONOMY_PLAYERS * 8_192;
/// Villagers one build order may name.
pub const MAX_BUILD_GROUP: usize = 16_384;
pub const MAX_PRODUCTION_QUEUE: usize = 15;

/// A Market commodity; wood, food and stone trade for gold.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TradeResource {
    Wood,
    Food,
    Stone,
}
impl TradeResource {
    pub const ALL: [Self; 3] = [Self::Wood, Self::Food, Self::Stone];
    /// The stockpile the commodity moves.
    pub const fn kind(self) -> ResourceKind {
        match self {
            Self::Wood => ResourceKind::Wood,
            Self::Food => ResourceKind::Food,
            Self::Stone => ResourceKind::Stone,
        }
    }
}
pub use aoe_core::{MARKET_MAX_PRICE, MARKET_MIN_PRICE};
/// Most 100-unit lots one bulk trade may carry (2,000,000 units).
pub const MARKET_MAX_LOTS: u32 = 20_000;
/// A player's Market commodity prices, in gold per 100 units.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MarketPrices {
    pub wood: u16,
    pub food: u16,
    pub stone: u16,
}
impl Default for MarketPrices {
    /// DE starts every commodity at 100 gold per 100 units.
    fn default() -> Self {
        Self {
            wood: 100,
            food: 100,
            stone: 100,
        }
    }
}

mod kinds;
pub use kinds::{Age, BuildingKind, Tech, TechMask, UnitKind};

/// A foundation is built by villagers; only a complete building works.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConstructionState {
    UnderConstruction,
    Complete,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum UnitTask {
    Idle,
    Moving,
    Gathering,
    Carrying,
    Returning,
    /// Walking to, or hitting, `UnitState::attack_target`.
    Attacking,
    /// 0 HP. The body is kept about a second so a client can animate the death.
    Dying,
    /// Adding construction progress to a foundation.
    Building,
    /// Standing on a farm and working it.
    Farming,
    Hunting,
    Shepherding,
    Fishing,
    /// Adding construction progress to a farm by sowing seed.
    Seeding,
    /// Walking away from a realm that cannot feed him: no order reaches him.
    Deserting,
}
pub use aoe_core::ResourceKind;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CarriedResource {
    pub kind: ResourceKind,
    pub amount: u16,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Stockpile {
    pub food: u32,
    pub wood: u32,
    pub gold: u32,
    pub stone: u32,
}
/// A technology that costs less for this viewer: `percent` off, which is six
/// per nearby player who already has it (`research_diffusion_percent`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResearchDiscount {
    pub tech: Tech,
    pub percent: u8,
}
/// Only the owning slot receives its quote and purchased locations. The
/// marks are (realm, tile, opacity percent), independent of map visibility.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpiesReport {
    pub gold: u32,
    #[serde(deserialize_with = "bounded_targets")]
    pub targets: Vec<PlayerId>,
    #[serde(deserialize_with = "bounded_kings")]
    pub kings: Vec<(PlayerId, aoe_core::TileCoord, u8)>,
}

/// Realm treasury in food, wood, gold, stone order. None holds fixed amounts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagerReserve {
    pub share: Option<u8>,
    pub peaks: [u32; 4],
    pub kept: [u32; 4],
    pub waiting: [bool; 4],
}

/// Every technology has at most one discount.
pub const MAX_RESEARCH_DISCOUNTS: usize = Tech::CODE_COUNT;
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GameplayPlayerState {
    pub player: PlayerId,
    pub stockpile: Stockpile,
    /// A count, with no gameplay ceiling. Storage is bounded by frame and
    /// retained-entity limits, independently of this scalar.
    pub population_used: u32,
    /// Space from completed owned buildings, without a gameplay ceiling.
    pub population_cap: u32,
    pub age: Age,
    /// Bit `1 << tech as u8` is set once researched.
    pub researched: u128,
    /// The player's Market commodity prices, in gold per 100 units.
    pub market_prices: MarketPrices,
    /// Credited Food/Wood/Gold/Stone deliveries in twelve live five-second
    /// simulation buckets. Excludes stock edits, trade and refunds.
    pub recent_deliveries: [u64; 4],
    /// Authoritative living units by current UnitKind, including cargo/shelters.
    #[serde(with = "census")]
    pub unit_counts: [u32; UnitKind::COUNT],
    /// Exact owned map tiles and millionths of total map area.
    pub held_tiles: u64,
    pub held_share_ppm: u32,
    /// The living army's current food bill per game minute.
    pub food_upkeep_per_minute: u32,
    /// A missed payment with no food left in the stockpile.
    pub food_upkeep_shortage: bool,
    /// What the buildings older than an hour cost per game minute, rounded up.
    pub wood_upkeep_per_minute: u32,
    /// That wood goes unpaid: those buildings, except Town Centers, train and
    /// research at half speed.
    pub wood_upkeep_shortage: bool,
    /// Cards of the player's field heroes, in id order.
    #[serde(deserialize_with = "super::heroes::bounded_heroes")]
    pub field_heroes: Vec<super::heroes::FieldHero>,
    /// Non-zero diffusion discounts on technologies, in ascending tech order.
    #[serde(deserialize_with = "bounded_research_discounts")]
    pub research_discounts: Vec<ResearchDiscount>,
    pub spies: SpiesReport,
    pub reserve: ManagerReserve,
}
/// The most recent damage taken. A client plays a hit reaction when `tick`
/// is newer than the one it last saw, and a swing for `attacker`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HitState {
    pub attacker: EntityId,
    pub tick: aoe_core::Tick,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProductionKind {
    Unit(UnitKind),
    Technology(Tech),
}

impl ProductionKind {
    pub fn unit(self) -> Option<UnitKind> {
        match self {
            Self::Unit(kind) => Some(kind),
            Self::Technology(_) => None,
        }
    }

    pub fn technology(self) -> Option<Tech> {
        match self {
            Self::Unit(_) => None,
            Self::Technology(tech) => Some(tech),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProductionState {
    /// Stable within this building even while older entries leave the queue.
    pub id: u64,
    pub kind: ProductionKind,
    pub progress_ticks: u64,
    pub total_ticks: u64,
}
/// Public visual state. One postcard byte outside an occupation.
/// The occupant roster is a separate, owner-only field in ordinary play.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(from = "u32", into = "u32")]
pub struct BuildingFlags(u32);

impl BuildingFlags {
    pub const fn new(gate_open: bool, occupied: bool) -> Self {
        Self((gate_open as u32) | ((occupied as u32) << 1))
    }

    pub const fn gate_open(self) -> bool {
        self.0 & 1 != 0
    }

    pub const fn occupied(self) -> bool {
        self.0 & 2 != 0
    }

    /// Adds what a seat under siege shows: soldiers holding their fire, the
    /// viewer's order to raze it, and occupation progress from 0 to 15.
    pub const fn with_siege(
        self,
        held: bool,
        razing: bool,
        progress: u8,
        occupier: Option<PlayerId>,
    ) -> Self {
        let progress = if progress > 15 { 15 } else { progress };
        let side = match occupier {
            Some(player) => player.0 as u32,
            None => 0,
        };
        Self(
            (self.0 & 3)
                | ((held as u32) << 2)
                | ((razing as u32) << 3)
                | ((progress as u32) << 4)
                | (side << 8),
        )
    }

    pub const fn fire_held(self) -> bool {
        self.0 & 4 != 0
    }

    pub const fn razing(self) -> bool {
        self.0 & 8 != 0
    }

    pub const fn occupation(self) -> u8 {
        (self.0 as u8) >> 4
    }

    /// Positive progress distinguishes player zero from an empty bar.
    pub fn occupier(self) -> Option<PlayerId> {
        (self.occupation() != 0).then_some(PlayerId((self.0 >> 8) as u16))
    }
}

impl From<u32> for BuildingFlags {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<BuildingFlags> for u32 {
    fn from(flags: BuildingFlags) -> Self {
        flags.0
    }
}

/// What a building costs its owner in wood, sent to the owner only.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BuildingUpkeep {
    /// Free until this tick.
    pub from: aoe_core::Tick,
    /// The wood price it costs a share of each minute.
    pub price: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GameplayBuildingState {
    pub id: EntityId,
    pub player: PlayerId,
    pub kind: BuildingKind,
    pub footprint: TileRect,
    pub construction: ConstructionState,
    /// Construction progress in thousandths; 1000 once complete.
    pub progress_permille: u16,
    /// Authoritative hit points; combat reads and writes these.
    pub hp: u16,
    pub max_hp: u16,
    /// Line of sight in tiles.
    pub los: u8,
    /// Food left on a farm (`Some(0)` is exhausted); `None` for other kinds.
    pub food_remaining: Option<u16>,
    #[serde(deserialize_with = "bounded_production")]
    pub production_queue: Vec<ProductionState>,
    /// A building at 0 HP is destroyed and reported in `building_removals`.
    pub last_hit: Option<HitState>,
    /// Age at the last observation; fog memory must not use the owner's live age.
    pub age: Age,
    pub flags: BuildingFlags,
    pub rally_point: Option<super::RallyPoint>,
    pub farm_reseeds: u8,
    pub upkeep: Option<BuildingUpkeep>,
    #[serde(deserialize_with = "super::garrison::bounded_garrison")]
    pub garrison: Vec<super::GarrisonUnitState>,
    /// Canonical endpoints of the raster span; absent for ordinary buildings.
    pub bridge_span: Option<aoe_core::BridgeSpan>,
}

impl GameplayBuildingState {
    pub fn queued_units(&self) -> impl Iterator<Item = UnitKind> + '_ {
        self.production_queue
            .iter()
            .filter_map(|entry| entry.kind.unit())
    }

    pub fn queued_technologies(&self) -> impl Iterator<Item = Tech> + '_ {
        self.production_queue
            .iter()
            .filter_map(|entry| entry.kind.technology())
    }

    pub fn researching(&self) -> Option<Tech> {
        self.production_queue.first()?.kind.technology()
    }

    pub fn contains_tile(&self, tile: aoe_core::TileCoord) -> bool {
        self.bridge_span
            .map_or_else(|| self.footprint.contains(tile), |span| span.contains(tile))
    }
}

/// A half-open run of owned tiles on one map row; never crosses unexplored tiles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HoldingSpan {
    pub player: PlayerId,
    pub y: i32,
    pub x0: i32,
    pub x1: i32,
}
pub const MAX_HOLDING_SPANS: usize = 8192;

impl super::ServerMessage {
    /// Builds the next bounded piece of an office raster; returns the offset to keep once queued.
    pub fn office_zone_batch(
        office: EntityId,
        vassal: bool,
        shape: &[super::OfficeZoneChunk],
        offset: usize,
    ) -> Option<(Self, usize)> {
        let chunks = shape
            .get(offset..)?
            .chunks(super::MAX_OFFICE_ZONE_CHUNKS)
            .next()?;
        let next = offset + chunks.len();
        Some((
            Self::OfficeZone {
                office,
                vassal,
                start: offset == 0,
                complete: next == shape.len(),
                chunks: chunks.to_vec(),
            },
            next,
        ))
    }
}

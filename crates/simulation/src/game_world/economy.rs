//! Authoritative village rules and bounded integer economy state.
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_map::ResourceKind;
use std::collections::BTreeSet;

mod benchmark;
mod buildings;
mod construction;
pub use construction::ConstructionWork;
pub(crate) use construction::camps::SavedCamps;
#[path = "economy/construction/demo.rs"]
mod demo;
pub use demo::{BehaviourScene, LateGameSeat, LateGameSeeded};
#[path = "economy/state/desertion.rs"]
mod desertion;
mod dropoff;
pub(crate) use dropoff::TripSite;
mod farm;
pub(crate) use farm::FarmProgress;
#[path = "economy/fishing/mod.rs"]
mod fishing;
#[path = "economy/garrison/mod.rs"]
mod garrison;
pub(crate) use garrison::controls::ShelterIntent;
pub(crate) use garrison::office::ShelterRecords;
#[path = "economy/construction/gates.rs"]
mod gates;
mod gathering;
#[path = "economy/construction/insert.rs"]
mod insertion;
pub use garrison::GarrisonedUnit;
pub(super) use gathering::DELIVERY_ONLY;
#[cfg(test)]
pub(crate) use gathering::GOLD_MINERS_PER_TILE;
pub(crate) use gathering::{GATHER_REFUSALS, HarvestProgress, WorkTarget};
mod hash;
mod land;
mod limits;
mod main_roads;
pub(crate) use land::walking::RouteGuide;
pub use land::{HoldingSpan, LandControl};
mod market;
pub(crate) use limits::MAX_ECONOMY_PLAYERS;
pub use limits::{BUILDINGS_PER_PLAYER, WorldLimits};
mod movement;
pub(crate) use movement::{road_cost, road_pace, road_reach};
mod navigation;
mod trade;
#[cfg(test)]
pub(crate) use trade::leg_gold;
pub(crate) mod placement;
mod scouting;
pub use scouting::ScoutWork;
mod start_site;
mod starting_kit;
#[path = "economy/state/mod.rs"]
mod state;
pub(crate) use state::Income;
mod tick;
pub use gathering::GatherWork;
pub(crate) use state::Economy;
pub use tick::TickPhase;
pub(crate) use training::army::ArmyOrders;
pub use training::production::{ProductionEntry, ProductionKind};
pub(crate) mod training;
#[path = "economy/state/upkeep.rs"]
mod upkeep;
#[path = "economy/state/wood.rs"]
mod wood;
pub use training::rally::{RallyPoint, RallyTarget};
pub(crate) use wood::WoodUpkeep;
pub use wood::{WOOD_UPKEEP_FREE_MINUTES, WOOD_UPKEEP_LEAVES, WOOD_UPKEEP_PRICE_MINUTES};
mod abbot;
#[path = "economy/construction/bridge.rs"]
pub(crate) mod bridge;
mod captain;
pub(crate) mod general;
pub(crate) use captain::WaitingArmy;
pub use general::{
    ArmyDispatch, ArmyReportView, GeneralMind, GeneralPlan, GeneralView, TodaysGeneral,
};
pub(crate) mod ranger;
pub(crate) mod spies;
mod steward;
pub use abbot::{AbbotGoal, AbbotOrder, AbbotStatus};
pub use captain::{
    ArmyMarch, CaptainActor, CaptainCompany, CaptainMind, CaptainOrder, CaptainPlan,
    CaptainSighting, CaptainSite, CaptainSoldier, CaptainState, CaptainStatus, CaptainView,
    CaptainWork, CompanyKind, CompanyStatus, RecruitView, TodaysCaptain,
};
pub use ranger::{RangerGoal, RangerOrder, RangerStatus};

pub(crate) use steward::{ERRANDS, ORDER_REFUSALS};
pub use steward::{
    STEWARD_RULES, STEWARD_SPANS, STEWARD_STALL_SECONDS, StewardRules, StewardSettings,
    StewardStatus, StewardWait, StewardWork,
};
mod vassal;
pub(in crate::game_world) mod wall;
pub use vassal::{
    VASSAL_LIMIT, VASSAL_RADIUS, VassalEffects, VassalJob, VassalJobs, VassalSettings, VassalSquad,
    VassalStatus, VassalWait,
};

pub(crate) use buildings::scaled_fish_trap_food;
pub use buildings::{BASE_FISH_TRAP_FOOD, BUILDING_RULES, BuildingRules, trainable_units};
pub(crate) use market::MarketCommodity;
pub use market::{MARKET_RULES, MarketPrices, MarketRules};

/// Builder IDs one construction order may hold, matching bounded wire decoding.
pub const MAX_BUILD_GROUP: usize = 16_384;

aoe_core::define_unit_kinds!();
aoe_core::define_building_kinds!();

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum ConstructionState {
    UnderConstruction,
    Complete,
    Planned,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum UnitTask {
    Idle,
    Moving,
    Gathering,
    Carrying,
    Returning,
    /// Walking to or hitting an attack target.
    Attacking,
    /// 0 HP; the body is kept briefly so a client can animate the death.
    Dying,
    Building,
    Farming,
    Hunting,
    Shepherding,
    Fishing,
    /// Constructing a farm by sowing seed.
    Seeding,
    /// A hungry soldier walking away for good.
    Deserting,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CarriedResource {
    pub kind: ResourceKind,
    pub amount: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stockpile {
    pub food: u32,
    pub wood: u32,
    pub gold: u32,
    pub stone: u32,
}
impl From<crate::UnitCost> for Stockpile {
    fn from(cost: crate::UnitCost) -> Self {
        Self {
            food: cost.food,
            wood: cost.wood,
            gold: cost.gold,
            stone: cost.stone,
        }
    }
}
impl From<Stockpile> for crate::UnitCost {
    fn from(cost: Stockpile) -> Self {
        Self {
            food: cost.food,
            wood: cost.wood,
            gold: cost.gold,
            stone: cost.stone,
        }
    }
}
impl Stockpile {
    pub(crate) fn deposit(&mut self, load: CarriedResource) {
        let amount = match load.kind {
            ResourceKind::Food => &mut self.food,
            ResourceKind::Wood => &mut self.wood,
            ResourceKind::Gold => &mut self.gold,
            ResourceKind::Stone => &mut self.stone,
        };
        *amount = amount.saturating_add(u32::from(load.amount));
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlayerEconomy {
    pub player: PlayerId,
    pub stockpile: Stockpile,
    pub(crate) reserve: state::reserve::Reserve,
    pub population_used: u32,
    pub(crate) upkeep_remainder: u32,
    pub(crate) upkeep_shortage: bool,
    /// Food the army went without, in eighths, that no meal or deserter has
    /// made up for.
    pub(crate) upkeep_hunger: u64,
    /// Part of a wood of building upkeep carried to the next second.
    pub(crate) wood_remainder: u32,
    /// Seconds to pay in full before the buildings work at full speed; 0 when paid.
    pub(crate) wood_short_seconds: u8,
    /// Space provided by completed owned buildings; no gameplay maximum.
    pub population_cap: u32,
    pub age: super::Age,
    /// Bit `1 << tech as u8` is set once researched.
    pub researched: u128,
    /// The player's Market commodity prices, in gold per 100 units.
    pub market_prices: MarketPrices,
}
#[path = "economy/construction/building.rs"]
mod building_state;
pub use building_state::{GameBuilding, SeatMark};

/// The single current rules table. Rates are hundredths of a resource / second;
/// speed is tiles / second. Scout speed remains the world's movement config.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillageRules {
    pub villager_speed_numerator: u32,
    pub villager_speed_denominator: u32,
    pub villager_capacity: u16,
    /// Food, wood, gold, stone (ResourceKind's canonical order).
    pub gather_hundredths_per_second: [u16; 4],
    pub town_center_side: i32,
    pub starting_villagers: u16,
    pub starting_stockpile: Stockpile,
    pub villager_food_cost: u32,
    pub villager_training_seconds: u32,
    pub production_queue_limit: usize,
    pub replacement_radius_tiles: i32,
    pub start_search_radius_tiles: i32,
}
const VILLAGER_TRAINING: crate::UnitTraining = crate::UNIT_COMBAT[UnitKind::Villager as usize]
    .training
    .expect("villager must have training terms");

pub const VILLAGE_RULES: VillageRules = VillageRules {
    villager_speed_numerator: 4,
    villager_speed_denominator: 5,
    villager_capacity: 10,
    gather_hundredths_per_second: [31, 39, 38, 36],
    town_center_side: 4,
    starting_villagers: 3,
    starting_stockpile: Stockpile {
        food: 200,
        wood: 200,
        gold: 100,
        stone: 200,
    },
    villager_food_cost: VILLAGER_TRAINING.cost.food,
    villager_training_seconds: VILLAGER_TRAINING.seconds,
    production_queue_limit: 15,
    replacement_radius_tiles: 10,
    start_search_radius_tiles: 32,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum EconomyError {
    #[error("diplomacy requires two different players in this match")]
    InvalidDiplomaticSeat,
    #[error("you have not met that realm yet")]
    UnmetRealm,
    #[error("end the war before offering an alliance")]
    DiplomacyAtWar,
    /// A truce runs: it cannot be broken.
    #[error("a truce runs between these realms")]
    DiplomacyTruce,
    #[error("the tribute amount is outside its allowed range")]
    InvalidTributeAmount,
    #[error("this Town Center already has a Steward or one in training")]
    StewardExists,
    #[error("this province already has a Governor or one in training")]
    GovernorExists,
    #[error("the Palace already holds or is training a seat of this role")]
    CouncillorExists,
    #[error("Steward settings are outside their allowed ranges")]
    InvalidStewardSettings,
    #[error("Vassal slider values must be between 0 and 100")]
    InvalidVassalSettings,
    #[error("the reserve share must be between 0 and 100")]
    InvalidReserve,
    #[error("entity does not exist")]
    UnknownEntity,
    #[error("the building garrison is full")]
    GarrisonFull,
    #[error("entity belongs to another player")]
    NotOwner,
    #[error("this unit kind cannot perform that command")]
    WrongUnitKind,
    #[error("resource node is unknown or exhausted")]
    InvalidResource,
    /// Somebody else has every place to work at it.
    #[error("no free place to work at the resource")]
    ResourceFull,
    #[error("not enough food to train the unit")]
    InsufficientFood,
    #[error("population space is full")]
    PopulationCap,
    #[error("production queue is full")]
    TrainingQueueFull,
    #[error("attack target is unknown, dead or friendly")]
    InvalidTarget,
    #[error("no reachable attack position within the bounded search")]
    NoAttackPosition,
    #[error("not enough resources")]
    InsufficientResources,
    #[error("town center footprint or spawn perimeter is unsuitable")]
    InvalidFootprint,
    #[error("building footprint contains unexplored terrain")]
    UnexploredFootprint,
    #[error("the building is already complete")]
    AlreadyComplete,
    #[error("that building kind cannot be constructed")]
    NotBuildable,
    #[error("a required completed building is missing")]
    RequirementMissing,
    #[error("the building is still under construction")]
    UnderConstruction,
    #[error("that building cannot research that technology")]
    NotResearchable,
    #[error("the technology is already researched")]
    AlreadyResearched,
    #[error("the player already has this technology queued")]
    ResearchBusy,
    #[error("the technology requirements are not met")]
    TechRequirementMissing,
    #[error("the farm is exhausted or already worked")]
    FarmUnavailable,
    #[error("a world-wide capacity is reached")]
    Capacity,
    /// An order's unit group is empty, repeats a unit or exceeds
    /// `MAX_BUILD_GROUP`, or the per-worker order queue is full.
    #[error("the order's group or wall length is outside its bounds")]
    OrderTooLarge,
    #[error("requires Feudal Age")]
    RequiresFeudalAge,
    #[error("requires Castle Age")]
    RequiresCastleAge,
    #[error("requires Imperial Age")]
    RequiresImperialAge,
    #[error("trading needs a completed Market")]
    NoMarket,
    #[error("player already has a starting village")]
    AlreadyStarted,
    #[error("village movement failed: {0}")]
    Movement(#[from] super::GameWorldError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GatherPhase {
    Approaching,
    Gathering,
    Returning,
    WaitingDropoff,
    WaitingApproach,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GatherTask {
    /// Diagnostic only. Cleared on each new order.
    woodlot: bool,
    node: u64,
    /// Set for a farmer: the farm building worked instead of a map node.
    pub(in crate::game_world) farm: Option<EntityId>,
    /// Set for a wildlife carcass rather than a map node or farm.
    pub(crate) animal: Option<EntityId>,
    /// Retain the food profession even after an exhausted carcass is removed.
    carcass_kind: Option<crate::AnimalKind>,
    fish: Option<aoe_map::ObjectKind>,
    tile: TileCoord,
    pub(crate) work_position: Option<aoe_core::WorldPosition>,
    kind: ResourceKind,
    phase: GatherPhase,
    approach_failures: u8,
    /// Delay exponent for the next interrupted approach, reset at work contact.
    approach_backoff: u8,
    /// Delay exponent for the next repick that finds no alternative node.
    repick_backoff: u8,
    /// Retain crowded-work clearance when other workers re-pick nearby nodes.
    crowded: bool,
    credits: u64,
    dropoff: Option<EntityId>,
    /// The building its owner clicked to bring this load to. Any near one serves without it.
    ordered_dropoff: Option<EntityId>,
    return_target: Option<TileCoord>,
    failed_dropoffs: BTreeSet<TileCoord>,
    retry_tick: u64,
    /// Skipped pure credit ticks; never hashed, see `gathering::sleep`.
    sleep: Option<gathering::GatherSleep>,
    /// The banked trips of a gatherer no person watches (`gathering::remote`).
    remote: Option<gathering::RemoteTrip>,
    /// When and where its current walk to work or home began, to time it on
    /// arrival (`gathering::remote::WalkPace`). Never hashed or saved.
    walk_started: Option<(u64, TileCoord)>,
    /// A parked gatherer's work spot and its share of the time there, in
    /// thousandths (`gathering::remote::ParkedSpots`). Never hashed or saved.
    office_spot: Option<(aoe_core::WorldPosition, u16)>,
}

/// A villager assigned to a foundation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BuildTask {
    pub(crate) building: EntityId,
    pub(crate) works_repair: bool,
    pub(crate) attempts: u8,
    pub(crate) queue: Vec<EntityId>,
}

impl super::GameWorld {
    pub fn limits(&self) -> WorldLimits {
        self.economy.limits
    }
    /// Replace the capacity limits (scale measurements only).
    pub fn set_limits(&mut self, limits: WorldLimits) {
        self.economy.limits = limits;
    }
    pub fn player_economy(&self, player: PlayerId) -> Option<PlayerEconomy> {
        self.economy.players.get(&player).copied()
    }
    pub fn players(&self) -> impl Iterator<Item = PlayerEconomy> + '_ {
        self.economy.players.values().copied()
    }
    pub fn gathering_kind(&self, id: EntityId) -> Option<ResourceKind> {
        self.economy.gatherers.get(&id).map(|task| task.kind)
    }
    /// Every gatherer in id order with its resource kind and the carcass it
    /// works, if any; one pass instead of a lookup per unit.
    pub fn gatherers(
        &self,
    ) -> impl Iterator<Item = (EntityId, ResourceKind, Option<EntityId>)> + '_ {
        self.economy
            .gatherers
            .iter()
            .map(|(id, task)| (*id, task.kind, task.animal))
    }
    /// Every unit a command report (Captain castle, army, controller or Steward
    /// manager) may name, possibly repeated: only these and loaded transports'
    /// reports read more than the unit itself. One pass, not per-unit lookups.
    pub fn command_report_units(&self) -> impl Iterator<Item = EntityId> + '_ {
        let captains = &self.economy.captains;
        captains
            .armies
            .keys()
            .chain(captains.controlled.keys())
            .chain(self.economy.generals.commands.keys())
            .chain(self.economy.stewards.controlled.keys())
            .copied()
    }
    pub fn loaded_transports(&self) -> impl Iterator<Item = (EntityId, usize)> + '_ {
        self.economy
            .cargo
            .iter()
            .map(|(id, cargo)| (*id, cargo.len()))
    }
    pub fn gather_target(&self, id: EntityId) -> Option<u64> {
        self.economy.gatherers.get(&id).map(|task| task.node)
    }
    pub fn take_resource_changes(&mut self) -> Vec<aoe_map::Depletion> {
        std::mem::take(&mut self.economy.depletions)
    }
}

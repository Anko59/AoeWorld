//! Mutable economy indexes and test-only work accounting.
use super::{
    BuildingKind, GameBuilding, GarrisonedUnit, PlayerEconomy, WorldLimits, farm, gathering,
    scouting, steward,
};
use crate::game_world::{IdList, IdMap, IdTree};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use std::collections::{BTreeMap, BTreeSet};
mod blocked;
mod buildings;
mod census;
mod income;
mod land;
pub(crate) use income::Income;
mod query;
pub(super) mod reserve;
pub(crate) mod roads;
use blocked::BlockedTiles;

#[cfg(test)]
mod blocked_tests;

#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct TickWork {
    pub(crate) training_buildings: usize,
    pub(crate) research_buildings: usize,
    pub(crate) spawn_units: usize,
    /// Cumulative gatherer visits, and those that slept through the step.
    pub(crate) gather_visits: usize,
    pub(crate) gather_slept: usize,
    pub(crate) builder_slept: usize,
    /// Occupant entries actually visited by garrison healing.
    pub(crate) garrison_units: usize,
    /// Cumulative buildings read by counts of a player's population space, and
    /// training buildings looked at when a player's population changed.
    pub(crate) housing_reads: usize,
    pub(crate) training_reads: usize,
    /// Cumulative Steward domains asked whether they cover a new building.
    pub(crate) steward_homes_read: usize,
    /// Cumulative members rewritten because others left their group.
    pub(crate) group_members_rewritten: usize,
}

/// Player, fish and the 32-tile area its ships start from.
pub(crate) type FishReachKey = (PlayerId, u64, (i32, i32));

#[derive(Debug, Default)]
pub(crate) struct Economy {
    pub(crate) managed: bool,
    pub(crate) camps: super::SavedCamps,
    pub(crate) army_orders: super::ArmyOrders,
    /// Observation only. Retained until a recruit stops marching, never
    /// cloned into a route report or included in a save.
    pub(crate) army_marches: BTreeMap<EntityId, (u64, TileCoord)>,
    /// Rebuilt from army_orders on load. A province reads only its own realm's bills.
    pub(crate) armies_by_player: BTreeSet<(PlayerId, u32)>,
    pub(crate) warship_purchases: u64,
    pub(crate) start_landmasses: u64,
    /// Independent movement domains. Water retains its navigation edges,
    /// land shares physical samples with route stepping and cost.
    pub(crate) water_ground: std::sync::Mutex<aoe_map::RouteGroundCache>,
    pub(crate) land_samples: land::Land,
    /// The land steps a leg search may take from each tile, shared by every
    /// player's search away from gates; forgotten with `land_samples`.
    pub(crate) step_masks: aoe_map::RouteStepMasks,
    pub(crate) land: std::sync::Mutex<super::land::Cache>,
    pub(crate) walking: super::land::walking::ZoneCache,
    pub(crate) census: std::sync::Mutex<census::Cache>,
    /// Living villagers on the map, used by foundation placement.
    pub(crate) villagers: BTreeMap<PlayerId, IdList>,
    pub(crate) office_income: crate::game_world::office::OfficeIncome,
    pub(crate) offices: crate::game_world::office::Offices,
    pub(crate) provinces: crate::game_world::office::Provinces,
    pub(crate) vassals: super::vassal::Manager,
    /// Roads between the towns of a player; not saved (see `main_roads`).
    pub(crate) main_roads: super::main_roads::Manager,
    pub(crate) generals: super::general::Manager,
    pub(crate) captains: super::captain::Manager,
    pub(crate) abbots: super::abbot::Manager,
    pub(crate) rangers: super::ranger::Manager,
    pub(crate) spies: super::spies::Manager,
    pub(crate) stewards: steward::Manager,
    pub(crate) steward_homes: IdMap<steward::Home>,
    /// Villagers seen idle: since when and where.
    pub(crate) steward_idle_since: BTreeMap<(PlayerId, EntityId), steward::IdleClock>,
    #[cfg(test)]
    pub(crate) tick_work: TickWork,
    pub(crate) garrison_orders: IdMap<EntityId>,
    pub(crate) shelter_intents: IdMap<super::garrison::controls::ShelterIntent>,
    pub(crate) town_bells: IdTree,
    /// Where armed enemies threaten offices' villagers; derived (`garrison/office.rs`).
    pub(crate) safety: super::garrison::office::Safety,
    /// Derived from live Steward garrison orders, at most one per Town Center.
    pub(crate) garrison_stewards: IdMap<EntityId>,
    /// New Stewards whose Town Center is full: their order stands, holding no place.
    pub(crate) steward_waiting: BTreeSet<EntityId>,
    /// A Castle may have several Vassals on their way. Index them by destination.
    pub(crate) garrison_vassals: BTreeSet<(EntityId, EntityId)>,
    pub(crate) garrison_reservations: IdMap<u8>,
    pub(crate) occupied_garrisons: IdTree,
    pub(crate) garrison_timers: super::garrison::timers::Timers,
    pub(crate) ejections: IdMap<(TileRect, Vec<GarrisonedUnit>)>,
    pub(crate) cargo: crate::game_world::changes::Reports<Vec<EntityId>>,
    pub(crate) transport_journeys: IdMap<super::super::navy::Journey>,
    pub(crate) navy: super::super::navy::FleetWork,
    pub(crate) embarked: IdMap<EntityId>,
    pub(crate) players: BTreeMap<PlayerId, PlayerEconomy>,
    pub(crate) combat_reward_remainders: BTreeMap<PlayerId, [u16; 4]>,
    pub(crate) combat_resources_credited: u64,
    /// Derived from living units, including garrisons and passengers.
    pub(crate) upkeep_units: BTreeMap<PlayerId, u32>,
    pub(crate) wood: super::WoodUpkeep,
    pub(crate) civilisations: Vec<Option<crate::civilisation::SeatRules>>,
    /// The catalogue those rules come from, when files name them (`snapshot/civilisations.rs`).
    pub(crate) catalogue: Option<[u8; 32]>,
    pub(crate) gather_effects: Vec<Option<crate::civilisation::GatherEffects>>,
    pub(crate) harvest_progress: BTreeMap<(PlayerId, u8), gathering::HarvestProgress>,
    pub(crate) team_bonuses: BTreeMap<PlayerId, crate::civilisation::TeamBonuses>,
    /// Allied team stat bonuses per seat (derived, `civilisation::team_stats`).
    pub(crate) team_stats: BTreeMap<PlayerId, crate::civilisation::TeamStats>,
    /// Owners whose population space is counted when the bulk load under way
    /// ends (`GameWorld::count_housing_once`); `None` outside one.
    pub(crate) housing_due: Option<BTreeSet<PlayerId>>,
    pub(crate) market_recovery: super::market::MarketRecovery,
    /// Market lots executed by every player, buys and sells alike. Telemetry
    /// only: not hashed and not snapshotted.
    pub(crate) market_lots_traded: u64,
    /// Gold earned by trade legs since this world was made or loaded (observation only).
    pub(crate) trade_gold: u64,
    pub(crate) sea_trade_gold: u64,
    /// Food paid to standing armies for upkeep since this world was made or
    /// loaded (observation only). Not hashed and not snapshotted.
    pub(crate) upkeep_food_paid: u64,
    /// Soldiers walking away hungry; rebuilt from their task on restore.
    pub(crate) deserters: IdTree,
    /// Since this world was made or loaded (observation only).
    pub(crate) soldiers_deserted: u64,
    /// Food spoiled since then (observation only).
    pub(crate) food_spoiled: u64,
    /// Researches started with a diffusion discount. Telemetry only: not
    /// hashed and not snapshotted.
    pub(crate) diffused_research_discounts: u64,
    /// Derived diffusion neighbours and discounts, recomputed after the
    /// events that change them. Not hashed and not snapshotted.
    pub(crate) diffusion: crate::game_world::research::DiffusionCache,
    pub(crate) income: BTreeMap<PlayerId, income::Income>,
    pub(crate) buildings: buildings::Buildings,
    pub(crate) farm_production: IdMap<farm::FarmProduction>,
    // Derived ordered worksets; building queues remain the canonical state.
    pub(crate) queues: super::training::timers::QueueTimers,
    pub(crate) active_training: IdTree,
    pub(crate) active_research: IdTree,
    /// All waiting and active units, including those behind research.
    pub(crate) queued_units: BTreeMap<PlayerId, usize>,
    pub(crate) research_choices: BTreeMap<PlayerId, crate::game_world::research::ResearchChoices>,
    /// Every building per player and kind, ascending by id: drop-off
    /// candidates and requirements read one player's buildings
    /// without scanning the world. Maintained as buildings are placed and
    /// removed; completion is checked per query.
    pub(crate) dropoffs: BTreeMap<(PlayerId, BuildingKind), Vec<EntityId>>,
    /// Derived complete road tiles; empty worlds skip all road lookups.
    pub(crate) roads: roads::Roads,
    pub(crate) blocked_tiles: BlockedTiles,
    pub(crate) open_gates: IdTree,
    /// Every gate building, ascending by id, maintained as buildings are
    /// placed and removed: the gate tick visits gates, never every building.
    pub(crate) gates: IdTree,
    /// Footprint tiles of every gate in `gates`, complete or not: region
    /// ground reads the gates near a chunk instead of rebuilding them all.
    pub(crate) gate_tiles: BTreeMap<TileCoord, EntityId>,
    /// Automatic Trade Cart and Cog runs (see `trade`).
    pub(crate) trade: IdMap<super::trade::TradeRun>,
    pub(crate) scouts: IdMap<scouting::AutoScout>,
    pub(crate) scout_searches: IdTree,
    /// Land with nothing left to explore, for the player's other scouts.
    pub(crate) scouted_out: BTreeMap<(PlayerId, Option<aoe_map::LandBucket>), scouting::ScoutedOut>,
    /// Of the last tick, for reports. Never hashed or saved.
    pub(crate) scout_work: scouting::ScoutWork,
    pub(crate) gatherers: gathering::Gatherers,
    /// Only for the counter `steward_gather_repeats`. Never hashed or saved.
    pub(crate) gather_refusals: gathering::RefusedPairs,
    pub(crate) work_positions: gathering::WorkPositions,
    /// Replay oracle switch: every gatherer steps every tick (sleep off).
    pub(crate) no_sleep: bool,
    /// Fish a player's ships from one area were proved unable to reach, with
    /// the start and water tile of the route that failed; each holds while
    /// the water regions still prove it (`fishing::note_ship_search_limit`).
    /// Not saved, like gather progress.
    pub(crate) fish_out_of_reach: BTreeMap<FishReachKey, (TileCoord, TileCoord)>,
    /// Unwatched gatherers walk their trips instead of banking them
    /// (`gathering::remote`): the replay oracle's switch, off by default.
    pub(crate) no_trips: bool,
    /// Trip drop-offs proved per work site (`dropoff::TripDropoffs`).
    pub(crate) trip_dropoffs: super::dropoff::TripDropoffs,
    /// How much longer than the straight line a seat's gatherers' walks take in this
    /// game (`gathering::remote::WalkPace`): office mode times trips by it.
    pub(crate) walk_pace: std::collections::BTreeMap<PlayerId, super::gathering::WalkPace>,
    /// The same over every seat's walkers: what a seat with none of its own takes.
    pub(crate) walk_pace_game: super::gathering::WalkPace,
    /// Units changed after last tick's gathering loop: they wake dozers.
    pub(crate) late_changed: Vec<EntityId>,
    /// Benchmark counters (`GameWorld::gather_work`). Not replay state.
    pub(crate) gather_work: super::gathering::GatherCounters,
    pub(crate) dispatch: super::construction::dispatch::ConstructionDispatch,
    pub(crate) foundations: super::construction::Foundations,
    pub(crate) builders: super::construction::Builders,
    pub(crate) commuting: IdMap<(u64, aoe_core::WorldPosition)>,
    pub(crate) construction: super::construction::ConstructionTimers,
    pub(crate) resource_recovery: super::super::resources::regeneration::ResourceRecovery,
    pub(crate) depletions: Vec<aoe_map::Depletion>,
    pub(crate) limits: WorldLimits,
}

/// Test-only work accounting, kept here: the architecture check reads a file
/// only up to its first test-only item.
impl Economy {
    #[cfg_attr(not(test), allow(unused_variables))]
    pub(super) fn note_housing_read(&mut self, player: PlayerId) {
        #[cfg(test)]
        {
            self.tick_work.housing_reads += super::buildings::BUILDING_RULES
                .iter()
                .filter(|rules| rules.population_support > 0)
                .filter_map(|rules| self.dropoffs.get(&(player, rules.kind)))
                .map(Vec::len)
                .sum::<usize>();
        }
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    pub(super) fn note_training_reads(&mut self, queues: usize) {
        #[cfg(test)]
        {
            self.tick_work.training_reads += queues;
        }
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    pub(super) fn note_steward_homes_read(&mut self, homes: usize) {
        #[cfg(test)]
        {
            self.tick_work.steward_homes_read += homes;
        }
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    pub(crate) fn note_group_rewrite(&mut self, members: usize) {
        #[cfg(test)]
        {
            self.tick_work.group_members_rewritten += members;
        }
    }
}

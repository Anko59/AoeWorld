//! The world at a sampled tick: the census (one pass over every unit) and the
//! engine's cumulative counters. A window reads the samples at its two ends
//! (differences of the cumulative ones) and between them (peaks and means).
use crate::game_score::choke::ChokeTotals;
use crate::perf_scale::stats::memory;
use aoe_core::PlayerId;
use aoe_simulation::{BuildingKind, GameWorld, OrderDemand, OrderIssuer};
use serde::{Deserialize, Serialize};

/// Names of the order issuers, in the order of `OrderIssuer`.
pub(in crate::game_score) const ISSUERS: [&str; 8] = [
    "player",
    "python_ai",
    "auto_scout",
    "steward",
    "vassal",
    "captain",
    "automation",
    "rust_ai",
];

/// What the engine counted for the orders of one issuer, since the start.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct IssuerTotals {
    /// Decisions that led to orders (a trip started, a manager order).
    pub decisions: u64,
    /// Movement orders asked for, and those that changed the unit's route.
    pub orders: u64,
    pub accepted: u64,
    /// Fresh route searches those orders started.
    pub route_searches: u64,
}

impl From<&OrderDemand> for IssuerTotals {
    fn from(demand: &OrderDemand) -> Self {
        Self {
            decisions: demand.decisions,
            orders: demand.orders,
            accepted: demand.accepted,
            route_searches: demand.route_searches,
        }
    }
}

/// The route scheduler's cumulative counters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct RouteTotals {
    pub orders: u64,
    pub searches_started: u64,
    pub solved_at_issue: u64,
    pub cache_hits: u64,
    pub stuck: u64,
    pub expired: u64,
    pub approached: u64,
    /// Route searches that ended without a route, and the search work they spent, by the kind of
    /// unit that asked (villager, soldier, siege, ship): wasted route work.
    pub failed: [u64; 4],
    pub failed_work: [u64; 4],
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Sample {
    pub tick: u64,
    pub units: u64,
    pub castle_unique_units: u64,
    pub buildings: u64,
    pub visible_tiles: u64,
    pub completed_town_centers: u64,
    pub villagers: u64,
    pub idle_villagers: u64,
    /// Those of computer players on closed ground (`StateCensus::villagers_shut_in`).
    #[serde(default)]
    pub villagers_shut_in: u64,
    /// Units in a watched province (`StateCensus::in_watched_province`).
    #[serde(default)]
    pub in_watched_province: u64,
    /// Movers waiting for a route, the 95th percentile of how long they had
    /// waited so far, and the longest wait (ticks).
    pub waiting: u64,
    pub wait_p95_ticks: u64,
    pub wait_p95_requester: Option<String>,
    pub oldest_wait_ticks: u64,
    pub routes: RouteTotals,
    /// The engine's named cumulative counters (`GameWorld::counters`), copied whole: a new
    /// counter reaches the windows with no harness edit.
    #[serde(default)]
    pub counters: std::collections::BTreeMap<String, u64>,
    /// Terrain answers composed from the map generator since the start
    /// (`Terrain::compositions`): what the package snapshot does not hold.
    #[serde(default)]
    pub terrain_compositions: u64,
    /// The search work of failed routes so far, by the call site that asked and the reason its
    /// searches failed (`file:line reason`; only those with failed work).
    #[serde(default)]
    pub failed_work_by_caller: std::collections::BTreeMap<String, u64>,
    /// The latest route searches that failed after 16 Ki work or more: call site, unit kind,
    /// start and goal tiles, reason and work.
    #[serde(default)]
    pub failed_route_samples: Vec<String>,
    pub issuers: [IssuerTotals; 8],
    /// Kills and losses of every seat since the start (a loss may be a
    /// building).
    pub kills: u64,
    pub losses: u64,
    pub combat_rewards: u64,
    /// Retaliation orders issued by Rust AI seats since the start.
    pub counter_attacks: u64,
    pub realm_meetings: u64,
    pub diplomacy_messages: u64,
    pub diplomacy_flares: u64,
    pub match_chat_messages: u64,
    pub allied_relic_victories: u64,
    pub market_lots_traded: u64,
    /// Spies revealed (hidden to seen) by attacking, Town Center or tower sight, or scouts (#2133).
    pub spies_revealed: u64,
    /// Villagers idle a minute outside every realm that a Steward took in (#2121).
    pub steward_strays_adopted: u64,
    pub wildlife_graze_steps: u64,
    /// Researches started at a diffusion discount (#2119).
    pub diffused_research_discounts: u64,
    /// Buildings whose id showed for the first time, since the start.
    pub buildings_born: u64,
    /// Technologies completed by every seat since the match started.
    pub technologies_researched: u64,
    /// Feudal, Castle and Imperial Ages reached by every seat since the match started.
    #[serde(default)]
    pub ages_advanced: u64,
    pub works_defences_repaired: u64,
    pub navy_passengers_landed: u64,
    #[serde(default)]
    pub vassal_forest_clearing_tiles: u64,
    #[serde(default)]
    pub trees_felled: u64,
    /// What the watch at the choke counts, in the staged scenarios; `None` elsewhere.
    pub choke: Option<ChokeTotals>,
    /// The necks of the map watched, in a game played from a stage; `None` elsewhere.
    #[serde(default)]
    pub necks_watched: Option<u64>,
    /// Resident memory of the process now, MiB: wall-clock noise, not game.
    pub resident_mib: u64,
}

/// The sample of `world`; `buildings_born` is the running count the caller
/// keeps (`Begun`).
pub(in crate::game_score) fn capture(
    world: &GameWorld,
    seats: usize,
    buildings_born: u64,
    realm: Option<PlayerId>,
) -> Sample {
    let included = |player| realm.is_none_or(|id| id == player);
    let census = world.state_census_for(realm);
    let mut buildings = 0;
    let mut completed_town_centers = 0;
    for building in world.buildings().filter(|b| included(b.player)) {
        buildings += 1;
        if building.kind == BuildingKind::TownCenter && building.is_complete() {
            completed_town_centers += 1;
        }
    }
    let stats = world.route_scheduler_stats();
    let metrics = &stats.metrics;
    let (mut kills, mut losses) = (0, 0);
    for seat in (0..seats).filter(|&seat| included(PlayerId(seat as u16))) {
        let (killed, lost) = world.player_combat_totals(PlayerId(seat as u16));
        kills += killed;
        losses += lost;
    }
    let mut issuers = [IssuerTotals::default(); 8];
    for (total, demand) in issuers.iter_mut().zip(world.order_demand()) {
        *total = demand.into();
    }
    debug_assert_eq!(OrderIssuer::RustAi as usize, ISSUERS.len() - 1);
    Sample {
        tick: world.tick().0,
        units: census.units,
        castle_unique_units: census.castle_unique_units,
        buildings,
        completed_town_centers,
        visible_tiles: world.visible_tile_count(),
        villagers: census.villagers,
        idle_villagers: census.idle_villagers,
        villagers_shut_in: census.villagers_shut_in,
        in_watched_province: census.in_watched_province,
        waiting: census.waiting,
        wait_p95_ticks: census.wait_p95_ticks,
        wait_p95_requester: census.wait_p95_requester.map(str::to_owned),
        oldest_wait_ticks: stats.oldest_wait_ticks,
        routes: RouteTotals {
            orders: metrics.orders,
            searches_started: metrics.searches_started,
            solved_at_issue: metrics.solved_at_issue,
            cache_hits: metrics.cache_hits,
            stuck: metrics.stuck,
            expired: metrics.expired,
            approached: metrics.approached,
            failed: failed_by_kind(&metrics.attribution, |class| class.failed),
            failed_work: failed_by_kind(&metrics.attribution, |class| class.failed_work),
        },
        counters: world.counters(),
        terrain_compositions: world.terrain().compositions(),
        // `file:line reason`: which call site, and why its searches failed.
        failed_work_by_caller: metrics
            .attribution
            .callers
            .iter()
            .flat_map(|(at, caller)| {
                caller
                    .failed_work_by_reason
                    .iter()
                    .zip(aoe_simulation::ROUTE_FAILURES)
                    .filter(|(work, _)| **work > 0)
                    .map(move |(work, reason)| (format!("{at} {reason}"), *work))
            })
            .collect(),
        failed_route_samples: metrics.attribution.large_samples.iter().cloned().collect(),
        issuers,
        kills,
        losses,
        combat_rewards: world.combat_resources_credited(),
        counter_attacks: 0,
        realm_meetings: world.realm_meetings(),
        diplomacy_messages: world.diplomacy_messages_sent(),
        diplomacy_flares: world.diplomacy_flares_sent(),
        match_chat_messages: world.match_chat_messages_sent(),
        allied_relic_victories: world.allied_relic_victories(),
        market_lots_traded: world.market_lots_traded(),
        spies_revealed: world.spies_revealed(),
        steward_strays_adopted: world.steward_strays_adopted(),
        wildlife_graze_steps: world.wildlife_graze_steps(),
        diffused_research_discounts: world.diffused_research_discounts(),
        buildings_born,
        technologies_researched: world
            .players()
            .filter(|seat| included(seat.player))
            .map(|seat| u64::from(seat.researched.count_ones()))
            .sum(),
        ages_advanced: world
            .players()
            .filter(|seat| included(seat.player))
            .map(|seat| {
                let ages = aoe_simulation::Tech::FeudalAge.bit()
                    | aoe_simulation::Tech::CastleAge.bit()
                    | aoe_simulation::Tech::ImperialAge.bit();
                u64::from((seat.researched & ages).count_ones())
            })
            .sum(),
        works_defences_repaired: world.works_defences_repaired(),
        navy_passengers_landed: world.navy_passengers_landed(),
        vassal_forest_clearing_tiles: world.vassal_forest_clearing_tiles(),
        trees_felled: world.trees_felled(),
        choke: None,
        necks_watched: None,
        resident_mib: memory()["rss_mib"].as_u64().unwrap_or(0),
    }
}

/// One number of the scheduler's route attribution, summed over the distances, for each kind of
/// unit (`ROUTE_CATEGORIES`: villager, soldier, siege, ship).
fn failed_by_kind(
    attribution: &aoe_simulation::RouteAttribution,
    value: fn(&aoe_simulation::RouteClass) -> u64,
) -> [u64; 4] {
    let mut out = [0; 4];
    for (total, by_distance) in out.iter_mut().zip(&attribution.classes) {
        *total = by_distance.iter().map(value).sum();
    }
    out
}

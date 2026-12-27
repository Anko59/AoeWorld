//! Generic strategy tunables from `ai/aoe_ai/config.py` and the Rust planner's
//! civilisation preferences.
mod validate;

use aoe_sdk::{Formation, UnitKind};

/// Default peace length of the diplomacy panel, in game seconds.
pub const PEACE_SECONDS: u32 = 10 * 60;

/// Preferred share of villagers per resource: food, wood, gold, stone.
pub type Shares = [f64; 4];

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Resolved by the headless runner only. Ordinary seats use Reference.
    #[serde(skip)]
    pub strategy: &'static dyn crate::Candidate,
    /// Which draft this is; shown in tournament reports.
    pub name: String,

    // --- decision pacing ---
    pub decision_hz: f64,
    /// Enable the bounded known-water crossing heuristic for army targets.
    pub bridge_retry_seconds: u64,
    /// A game rule, not a performance limit: the server refuses orders past
    /// 100 per game second, and 40 per decision at `decision_hz` 2 stays below
    /// it. Work the budget holds back stays in the plan and is issued by a
    /// later decision; nothing is dropped.
    pub orders_per_decision: u32,
    pub diplomacy_detachment_size: usize,
    pub diplomacy_threat_radius: f64,
    pub diplomacy_offer_interval_seconds: u64,
    pub diplomacy_recipient_interval_seconds: u64,
    pub diplomacy_hold_seconds: u64,
    pub diplomacy_tribute_amount: u32,
    pub diplomacy_tribute_interval_seconds: u64,
    /// A performance limit kept on purpose (#1688): a site search walks every
    /// candidate tile of a layer. Its state persists in `build_site_searches`,
    /// so the next decision resumes where this one stopped.
    pub site_queries_per_decision: u32,

    // --- economy ---
    pub base_villagers: u32,
    pub castle_villagers: u32,
    pub castle_army_min: u32,
    pub castle_knight_weight: f64,
    pub imperial_villagers: u32,
    pub imperial_army_min: u32,
    pub town_center_queue: u32,
    pub house_margin: u32,
    pub worker_dwell_seconds: u64,
    pub house_pending: u32,
    pub dark_shares: Shares,
    pub feudal_shares: Shares,
    pub castle_shares: Shares,
    pub castle_gold_boost: f64,
    /// Food and wood floors; the other resources have none (0).
    pub castle_worker_floors: Shares,
    pub imperial_shares: Shares,
    pub dropoff_distance: i32,
    pub wood_camp_contact_tiles: i32,
    pub max_gather_distance: i32,
    pub wood_gather_distance: i32,
    pub ore_gather_distance: i32,
    pub workers_per_center: u32,
    pub expand_workers_per_center: u32,
    pub settlement_spacing: i32,
    pub market_interval_seconds: u64,
    pub market_max_sale_lots: u32,
    pub market_gold_reserve: u32,
    pub market_stone_gold_floor: u32,
    pub market_emergency_sale_lots: u32,
    pub market_emergency_stone_reserve: u32,
    pub market_wood_reserve: u32,
    pub market_food_reserve: u32,
    pub market_stone_reserve: u32,
    pub hunt_distance: i32,
    pub relic_collect_distance: i32,
    pub farm_target: u32,
    pub farm_reseed_queue: u32,
    pub reseed_settle_seconds: u64,
    pub farm_refusal_wait_seconds: u64,

    // --- construction ---
    pub wood_reserve: u32,
    pub plan_timeout_seconds: u64,
    pub build_search_radius: i32,
    pub building_gap: i32,
    /// Seconds an order kind waits after the server reports a world limit.
    pub world_limit_wait_seconds: u64,

    // --- settlement defences ---
    pub fortifications: bool,
    pub fort_threat_radius: i32,
    pub fort_frontier_radius: i32,
    pub fort_threat_seconds: u64,
    pub fort_alert_cell: i32,
    pub fort_alert_limit: usize,
    pub fort_towers_per_frontier: u32,
    pub fort_workers_per_tower: u32,
    pub fort_wall_workers: u32,
    pub fort_interval_seconds: u64,
    pub fort_tower_coverage: i32,
    pub fort_wood_float: u32,
    pub fort_stone_float: u32,
    pub fort_site_radius: i32,
    pub fort_lane_tower_offset: i32,
    pub fort_lane_tower_radius: i32,
    pub fort_frontier_distance: i32,
    pub fort_lane_distances: [i32; 3],
    pub fort_wall_wing: i32,

    // --- age ---
    pub loom_villagers: u32,
    pub feudal_villagers: u32,

    // --- military ---
    pub army_min_villagers: u32,
    /// Minimum current army supplies after beginning military production.
    pub army_food_reserve_minutes: u32,
    /// Additional food reserve per idle soldier outside an emergency defence.
    pub idle_army_food_reserve_minutes: u32,
    /// Expected credited food per minute from one additional farmer.
    pub upkeep_food_per_worker_minute: u32,
    pub upkeep_max_food_share: f64,
    /// Expected credited wood per minute from one additional woodcutter.
    pub upkeep_wood_per_worker_minute: u32,
    pub upkeep_max_wood_share: f64,
    /// Minutes of the wood bill left in stock by anything that costs wood.
    pub upkeep_wood_reserve_minutes: u32,
    pub emergency_army_villagers: u32,
    /// Spearmen : archers : skirmishers, in this order.
    pub army_mix: Vec<(UnitKind, f64)>,
    /// Scale a unit's relative combat or price advantage into recruitment weight.
    pub civilisation_army_bias: f64,
    /// A producer needs at least this advantage to reshape the build order.
    pub civilisation_min_advantage: f64,
    /// Additional recruitment weight for a Castle unit in its own roster.
    pub civilisation_unique_weight: f64,
    /// Equivalent fielded units for a technology that opens unique-unit production.
    pub civilisation_alternate_site_research_weight: f64,
    /// Reserve the first Castle training orders for the civilisation's army.
    pub civilisation_castle_opening_units: u32,
    pub civilisation_specialist_producers: usize,
    pub army_line_weight: f64,
    pub army_counter_weight: f64,
    pub army_counter_bonus_cap: u32,
    pub army_siege_weight: f64,
    pub army_siege_bonus_cap: u32,
    pub army_training_queue: u32,
    pub army_train_orders: u32,
    pub optional_research_food_float: u32,
    pub optional_research_wood_float: u32,
    pub research_retry_seconds: u64,
    pub max_barracks: u32,
    pub max_ranges: u32,

    // --- optional river fleet ---
    pub fishing_ships: u32,
    pub warships: u32,
    pub dock_search_radius: i32,
    pub naval_settle_seconds: u64,
    pub naval_scout_tiles: i32,
    /// Maximum tiles expanded per obstructed approach.
    pub naval_detour_budget: usize,
    pub landing_gap_tiles: i32,
    pub landing_detour: f64,
    pub landing_min_soldiers: usize,
    pub landing_min_villagers: usize,
    pub landing_review_seconds: u64,
    pub landing_site_seconds: u64,
    pub landing_attack_seconds: u64,

    // --- scouting ---
    pub scout_ring_step: i32,
    pub scout_max_radius: i32,
    pub scout_unreachable_tiles: i32,
    /// Distinct routes refused from one tile before asking for local exploration.
    pub scout_unreachable_routes: u32,
    pub scout_settle_seconds: u64,
    /// An army marches to a far target in hops of this many tiles.
    pub march_hop_tiles: i32,
    pub march_group_tiles: i32,
    pub march_group_members: usize,
    pub army_formation: Formation,
    pub march_pause_seconds: u64,
    pub march_stall_seconds: u64,
    pub gather_fail_seconds: u64,
    pub gather_unreachable_seconds: u64,
    /// Seconds a site refused as unreachable stays refused (a blocked edge may clear).
    pub site_unreachable_seconds: u64,

    /// A performance limit kept on purpose (#1688): each land query is a
    /// pathfinding search through the SDK, and late seats spent a fifth of
    /// their decisions on them. A callers' unanswered query returns
    /// `None`/`Pending`, keeps its state and resumes next decision.
    pub land_queries_per_decision: u32,
    pub idle_land_query_reserve: u32,
    /// Exact endpoint screening and surveys start in large Castle economies.
    pub late_economy_min_villagers: usize,
    pub worker_view_cell_tiles: i32,
    pub worker_view_idle_minimum: usize,
    pub worker_view_seconds: u64,
    pub worker_view_interval_seconds: u64,
    pub worker_view_revisit_seconds: u64,
    pub land_retry_seconds: u64,
    pub land_cache_entries: usize,
    /// Proven march routes a seat remembers, and how far from one a group may
    /// stand and still join it by a short proven link.
    pub march_route_memory: usize,
    pub march_route_join_tiles: i32,

    // --- combat ---
    pub attack_army_size: u32,
    pub army_muster_tiles: i32,
    pub retreat_fraction: f64,
    pub defend_radius: i32,
    pub combat_engage_tiles: i32,
    pub combat_targets_per_cell: usize,
    pub combat_engage_route_queries: u32,
    pub combat_group_min: usize,
    pub site_guard_tiles: i32,
    pub site_watch_seconds: u64,
    pub threat_seconds: u64,
    pub raid_hold_seconds: u64,
    pub raid_shelter_radius: i32,
    pub raid_worker_radius: i32,
    pub raid_worker_orders: usize,
    pub raid_worker_land_queries: u32,
    pub raid_worker_retry_seconds: u64,
    pub raid_general_retry_seconds: u64,
    pub counter_seconds: u64,
    pub counter_min_soldiers: u32,
    pub rally_offset: i32,
    pub rally_scan_trainers: usize,
    pub rally_retry_seconds: u64,
    /// A wound counts as ours when a soldier of ours stood this many tiles away.
    pub hit_reach: i32,
    pub attack_refusal_wait_seconds: u64,
    pub predator_worker_radius: i32,
    pub predator_defender_radius: i32,
    pub predator_soldier_group: u32,
    pub predator_worker_group: u32,
    /// Stop army spending while the Castle Age price is saved for.
    pub castle_first: bool,

    // --- management units ---
    pub castles: u32,
    pub castle_stone_share: f64,
    pub town_centers: u32,
    pub expand_villagers: u32,
    pub expand_distance: i32,
    pub expansion_wood_float: u32,
    /// Tiles from its Town Center a Steward's domain reaches (the server's
    /// `STEWARD_RULES.radius_tiles`).
    pub steward_domain_tiles: i32,
    pub vassals: u32,
    pub generals: u32,
    pub save_for_management: bool,
    pub save_seconds: u64,
    pub save_pause_seconds: u64,
    /// General unit-mix sliders: infantry, archers, heavy cavalry, siege, scouts.
    pub general_mix: [u8; 5],
    pub general_train: bool,
    pub general_refill_below: u32,
    pub general_attack_army: u32,
    pub general_retreat_army: u32,
    /// An idle soldier outside any army musters after this long.
    pub muster_idle_seconds: u64,
    /// Soldiers this close to the muster point count as mustered.
    pub muster_radius: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            strategy: &crate::Reference,
            name: "baseline".to_owned(),
            decision_hz: 2.0,
            bridge_retry_seconds: 30,
            orders_per_decision: 40,
            diplomacy_detachment_size: 12,
            diplomacy_threat_radius: 20.0,
            diplomacy_offer_interval_seconds: 60,
            diplomacy_recipient_interval_seconds: 15,
            diplomacy_hold_seconds: 90,
            diplomacy_tribute_amount: 100,
            diplomacy_tribute_interval_seconds: 180,
            site_queries_per_decision: 4,
            base_villagers: 60,
            castle_villagers: 28,
            castle_army_min: 12,
            castle_knight_weight: 1.0,
            imperial_villagers: 40,
            imperial_army_min: 24,
            town_center_queue: 2,
            house_margin: 4,
            worker_dwell_seconds: 20,
            house_pending: 2,
            dark_shares: [0.60, 0.32, 0.08, 0.0],
            feudal_shares: [0.46, 0.30, 0.24, 0.0],
            castle_shares: [0.43, 0.40, 0.17, 0.0],
            castle_gold_boost: 0.23,
            castle_worker_floors: [0.24, 0.18, 0.0, 0.0],
            imperial_shares: [0.40, 0.25, 0.35, 0.0],
            dropoff_distance: 9,
            wood_camp_contact_tiles: 2,
            max_gather_distance: 70,
            wood_gather_distance: 256,
            ore_gather_distance: 160,
            workers_per_center: 60,
            expand_workers_per_center: 30,
            settlement_spacing: 28,
            market_interval_seconds: 8,
            market_max_sale_lots: 64,
            market_gold_reserve: 1400,
            market_stone_gold_floor: 650,
            market_emergency_sale_lots: 3,
            market_emergency_stone_reserve: 500,
            market_wood_reserve: 800,
            market_food_reserve: 1200,
            market_stone_reserve: 1400,
            hunt_distance: 30,
            relic_collect_distance: 48,
            farm_target: 6,
            farm_reseed_queue: 4,
            reseed_settle_seconds: 2,
            farm_refusal_wait_seconds: 30,
            wood_reserve: 50,
            plan_timeout_seconds: 60,
            build_search_radius: 18,
            building_gap: 2,
            world_limit_wait_seconds: 30,
            fortifications: true,
            fort_threat_radius: 96,
            fort_frontier_radius: 192,
            fort_threat_seconds: 180,
            fort_alert_cell: 8,
            fort_alert_limit: 64,
            fort_towers_per_frontier: 2,
            fort_workers_per_tower: 30,
            fort_wall_workers: 60,
            fort_interval_seconds: 12,
            fort_tower_coverage: 12,
            fort_wood_float: 50,
            fort_stone_float: 100,
            fort_site_radius: 6,
            fort_lane_tower_offset: 8,
            fort_lane_tower_radius: 2,
            fort_frontier_distance: 12,
            fort_lane_distances: [12, 18, 24],
            fort_wall_wing: 5,
            loom_villagers: 10,
            feudal_villagers: 21,
            army_min_villagers: 18,
            army_food_reserve_minutes: 1,
            idle_army_food_reserve_minutes: 1,
            upkeep_food_per_worker_minute: 14,
            upkeep_max_food_share: 0.25,
            upkeep_wood_per_worker_minute: 14,
            upkeep_max_wood_share: 0.25,
            upkeep_wood_reserve_minutes: 1,
            emergency_army_villagers: 6,
            army_mix: vec![
                (UnitKind::Spearman, 4.0),
                (UnitKind::Archer, 3.0),
                (UnitKind::Skirmisher, 3.0),
            ],
            civilisation_army_bias: 5.0,
            civilisation_min_advantage: 0.12,
            civilisation_unique_weight: 8.0,
            civilisation_alternate_site_research_weight: 2.0,
            civilisation_castle_opening_units: 3,
            civilisation_specialist_producers: 2,
            army_line_weight: 1.0,
            army_counter_weight: 3.0,
            army_counter_bonus_cap: 20,
            army_siege_weight: 2.0,
            army_siege_bonus_cap: 150,
            army_training_queue: 2,
            army_train_orders: 8,
            optional_research_food_float: 100,
            optional_research_wood_float: 75,
            research_retry_seconds: 5,
            max_barracks: 2,
            max_ranges: 2,
            fishing_ships: 1,
            warships: 2,
            dock_search_radius: 12,
            naval_settle_seconds: 2,
            naval_scout_tiles: 24,
            naval_detour_budget: 128,
            landing_gap_tiles: 6,
            landing_detour: 1.5,
            landing_min_soldiers: 3,
            landing_min_villagers: 10,
            landing_review_seconds: 12,
            landing_site_seconds: 5,
            landing_attack_seconds: 30,
            scout_ring_step: 13,
            scout_max_radius: 120,
            scout_unreachable_tiles: 100,
            scout_unreachable_routes: 2,
            scout_settle_seconds: 2,
            march_hop_tiles: 48,
            march_group_tiles: 16,
            march_group_members: 256,
            army_formation: Formation::Line,
            march_pause_seconds: 5,
            march_stall_seconds: 60,
            gather_fail_seconds: 20,
            gather_unreachable_seconds: 180,
            site_unreachable_seconds: 30,
            land_queries_per_decision: 16,
            idle_land_query_reserve: 8,
            late_economy_min_villagers: 128,
            worker_view_cell_tiles: 64,
            worker_view_idle_minimum: 4,
            worker_view_seconds: 2,
            worker_view_interval_seconds: 6,
            worker_view_revisit_seconds: 30,
            land_retry_seconds: 10,
            land_cache_entries: 1024,
            march_route_memory: 16,
            march_route_join_tiles: 16,
            attack_army_size: 12,
            army_muster_tiles: 16,
            retreat_fraction: 0.4,
            defend_radius: 24,
            combat_engage_tiles: 8,
            combat_targets_per_cell: 12,
            combat_engage_route_queries: 4,
            combat_group_min: 16,
            site_guard_tiles: 12,
            site_watch_seconds: 2,
            threat_seconds: 20,
            raid_hold_seconds: 8,
            raid_shelter_radius: 12,
            raid_worker_radius: 8,
            raid_worker_orders: 4,
            raid_worker_land_queries: 4,
            raid_worker_retry_seconds: 3,
            raid_general_retry_seconds: 20,
            counter_seconds: 300,
            counter_min_soldiers: 6,
            rally_offset: 7,
            rally_scan_trainers: 8,
            rally_retry_seconds: 8,
            hit_reach: 12,
            attack_refusal_wait_seconds: 30,
            predator_worker_radius: 6,
            predator_defender_radius: 12,
            predator_soldier_group: 2,
            predator_worker_group: 4,
            castle_first: false,
            castles: 1,
            castle_stone_share: 0.22,
            town_centers: 1,
            expand_villagers: 30,
            expand_distance: 28,
            expansion_wood_float: 100,
            steward_domain_tiles: 100,
            vassals: 1,
            generals: 1,
            save_for_management: true,
            save_seconds: 240,
            save_pause_seconds: 180,
            general_mix: [35, 30, 20, 10, 5],
            general_train: true,
            general_refill_below: 95,
            general_attack_army: 30,
            general_retreat_army: 10,
            muster_idle_seconds: 60,
            muster_radius: 6.0,
        }
    }
}

/// Keep the economy free in peace. Under threat, widen defences and staff them
/// faster while connecting fewer roads.
pub(crate) const VASSAL_PEACE: [u8; 3] = [50, 50, 0];
pub(crate) const VASSAL_THREAT: [u8; 3] = [65, 35, 65];

impl Config {
    /// Check resolved candidate numbers against default signs and required positive sizes.
    pub fn validate_against_default(&self) -> Result<(), String> {
        let value = serde_json::to_value(self).map_err(|error| error.to_string())?;
        let default = serde_json::to_value(Self::default()).map_err(|error| error.to_string())?;
        validate::numbers(&value, &default, "$")
    }
}

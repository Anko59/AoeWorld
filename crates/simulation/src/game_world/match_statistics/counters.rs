//! Named cumulative engine counters, exposed for observation only.
//! Adding a counter takes one line here and one row in `gates/benchmark/rows.json`.
use crate::GameWorld;
use std::collections::BTreeMap;

/// The mover and ride passes exposed as `pass_<name>` (`route_scheduler/passes.rs`).
const MOVER_PASSES: [&str; 9] = [
    "carrier_steps_riding",
    "carrier_steps_other",
    "lone_steps_seen",
    "lone_steps_unseen",
    "park_visits",
    "lone_ride_visits",
    "rider_groups_placed_plain",
    "rider_groups_placed_attack",
    "roads_offered",
];

impl GameWorld {
    /// Count occupied components after site search. Uniform grass is one continent.
    pub fn record_start_landmasses(
        &mut self,
        masses: Option<&crate::LandMasses>,
        centers: &[aoe_core::TileCoord],
    ) {
        self.economy.start_landmasses = match masses {
            Some(map) => centers
                .iter()
                .map(|&tile| map.id(tile))
                .filter(|&id| id != 0)
                .collect::<std::collections::BTreeSet<_>>()
                .len() as u64,
            None => u64::from(!centers.is_empty()),
        };
    }

    /// Cumulative engine counters since this world was made or loaded.
    pub fn counters(&self) -> BTreeMap<String, u64> {
        let mut counters = BTreeMap::new();
        self.waste.report(&mut counters);
        counters.insert("deals_accepted".into(), self.deals_accepted());
        counters.insert(
            "domains_captured".to_owned(),
            self.diplomacy.domains_captured,
        );
        counters.insert(
            "capture_ground_tiles".into(),
            self.diplomacy.capture_ground_tiles,
        );
        counters.insert("domains_traded".into(), self.diplomacy.domains_traded);
        counters.insert("truces_started".into(), self.diplomacy.truces_started);
        counters.insert("seats_razed".to_owned(), self.diplomacy.seats_razed);
        counters.insert(
            "deer_loads_started".into(),
            self.wildlife.deer_loads_started,
        );
        self.idle_spacing.census.report(&mut counters);
        counters.insert(
            "regrowth_deferred".to_owned(),
            self.route_metrics.regrowth_deferred,
        );
        counters.insert("start_landmasses".to_owned(), self.economy.start_landmasses);
        counters.insert(
            "formations_parked".to_owned(),
            self.formations_parked_total(),
        );
        counters.insert("movers_visited".to_owned(), self.movement_visits());
        counters.insert("groups_visited".to_owned(), self.group_visits());
        counters.insert(
            "traders_visited".to_owned(),
            self.agenda.visited(crate::game_world::agenda::Phase::Trade),
        );
        counters.insert("trade_gold".to_owned(), self.economy.trade_gold);
        counters.insert("sea_trade_gold".to_owned(), self.economy.sea_trade_gold);
        counters.insert("upkeep_food_paid".to_owned(), self.economy.upkeep_food_paid);
        counters.insert(
            "soldiers_deserted".to_owned(),
            self.economy.soldiers_deserted,
        );
        counters.insert("food_spoiled".to_owned(), self.economy.food_spoiled);
        counters.insert("upkeep_wood_paid".to_owned(), self.economy.wood.paid);
        counters.insert("members_steered".to_owned(), self.members_steered());
        counters.insert("hidden_cameras".to_owned(), self.vision.hidden_cameras);
        counters.insert("captain_returns".to_owned(), self.economy.captains.returns);
        counters.insert(
            "army_survey_work".to_owned(),
            self.economy.captains.survey_work,
        );
        counters.insert("army_bridges".to_owned(), self.economy.captains.bridges);
        counters.insert(
            "general_dispatches".to_owned(),
            self.economy.generals.dispatches,
        );
        let skipped = self
            .passes
            .visited(crate::game_world::Pass::ClashLooksSkipped);
        counters.insert("clash_looks_skipped".to_owned(), skipped);
        counters.insert(
            "building_volleys".to_owned(),
            self.route_metrics.building_volleys,
        );
        counters.insert("clash_searches".to_owned(), self.combat.held.clash_searches);
        self.economy.navy.crossings.report(&mut counters);
        counters.insert("naval_weapon_hits".to_owned(), self.naval_weapon_hits());
        counters.insert(
            "manager_reserve_refusals".to_owned(),
            self.players().map(|p| p.reserve_refusals()).sum(),
        );
        counters.insert(
            "warship_purchases".to_owned(),
            self.economy.warship_purchases,
        );
        counters.insert(
            "scout_reports_shared".to_owned(),
            self.shared_scout_reports(),
        );
        for (i, key) in [
            "entered",
            "turns",
            "members",
            "arrived",
            "tactical",
            "blocked",
            "merged",
            "merged_members",
            "plans",
            "route_work",
            "route_reuses",
            "renewed",
            "reinforcements",
            "anchor_ticks",
        ]
        .iter()
        .enumerate()
        {
            counters.insert(format!("column_{key}"), self.formations.columns[i]);
        }
        let routes = &self.route_metrics;
        counters.insert("collective_turns".to_owned(), routes.collective_turns);
        counters.insert("sector_looks".to_owned(), routes.sector_looks);
        counters.insert("sector_support".to_owned(), routes.sector_support);
        counters.insert("local_starts".to_owned(), routes.local_starts);
        counters.insert("ship_courses".to_owned(), routes.ship_courses);
        counters.insert("field_steps".to_owned(), routes.field_steps);
        counters.insert("outpost_rallies".to_owned(), routes.outpost_rallies);
        counters.insert("outpost_relays".to_owned(), routes.outpost_relays);
        counters.insert("outpost_turns".to_owned(), routes.outpost_turns);
        counters.insert("held_approaches".to_owned(), routes.held_approaches);
        counters.insert("buildings_passed".to_owned(), routes.buildings_passed);
        counters.insert("commute_starts".to_owned(), routes.commute_starts);
        counters.insert("commute_arrivals".to_owned(), routes.commute_arrivals);
        counters.insert("commute_fallbacks".to_owned(), routes.commute_fallbacks);
        counters.insert("strategic_legs".to_owned(), routes.strategic_legs);
        counters.insert("sites_cut_off".to_owned(), routes.sites_cut_off);
        counters.insert("sites_occupied".to_owned(), routes.sites_occupied);
        counters.insert("crew_searches".to_owned(), routes.crew_searches);
        counters.insert(
            "buildings_pulled_down".to_owned(),
            routes.buildings_pulled_down,
        );
        counters.insert("builders_carried_on".to_owned(), routes.builders_carried_on);
        counters.insert(
            "no_way_off_foundation".to_owned(),
            routes.no_way_off_foundation,
        );
        counters.insert("idle_hands_sent".to_owned(), routes.idle_hands_sent);
        counters.insert(
            "loaned_builders_returned".to_owned(),
            routes.loaned_builders_returned,
        );
        counters.insert("steward_places_kept".to_owned(), routes.steward_places_kept);
        let farther = self.gather_work().farther_trees;
        counters.insert("farther_trees".to_owned(), farther);
        counters.insert("sites_to_vassal".to_owned(), routes.sites_to_vassal);
        counters.insert("bridges_reused".to_owned(), routes.bridges_reused);
        let camps = self.economy.camps.values();
        let camps = camps.map(|camps| camps.0.len() as u64).sum::<u64>();
        counters.insert("war_camps".to_owned(), camps);
        counters.insert("column_proposals".to_owned(), routes.column_proposals);
        counters.insert("formation_landings".to_owned(), self.formations.arrivals);
        counters.insert("file_soldier_ticks".to_owned(), self.ranks.soldier_ticks);
        counters.insert("army_soldiers".to_owned(), routes.army_soldiers);
        counters.insert("army_route_queries".to_owned(), routes.army_route_queries);
        counters.insert("army_arrivals".to_owned(), routes.army_arrivals);
        counters.insert("army_arrival_ticks".to_owned(), routes.army_arrival_ticks);
        counters.insert("radial_visits".to_owned(), routes.radial_visits);
        counters.insert("field_rallies".to_owned(), routes.field_rallies);
        counters.insert("fighters_turned".to_owned(), routes.fighters_turned);
        counters.insert("town_recesses".to_owned(), routes.town_recesses);
        counters.insert("woodlot_returns".to_owned(), routes.woodlot_returns);
        counters.insert("distant_timber".to_owned(), routes.distant_timber);
        counters.insert("woodlot_paid".to_owned(), routes.woodlot_paid);
        counters.insert("fields_prepaid".to_owned(), routes.fields_prepaid);
        counters.insert("fields_left".to_owned(), routes.fields_left);
        counters.insert("labour_neighbours".to_owned(), routes.labour_neighbours);
        counters.insert("labour_rounds".to_owned(), routes.labour_rounds);
        counters.insert("labour_wakes".to_owned(), routes.labour_wakes);
        counters.insert(
            "office_villagers_lost".to_owned(),
            routes.office_villagers_lost,
        );
        counters.insert("office_sorties".to_owned(), routes.office_sorties);
        counters.insert("labour_waits".to_owned(), routes.labour_waits);
        counters.insert("paused_sites".to_owned(), routes.paused_sites);
        counters.insert(
            "sites_without_street".to_owned(),
            routes.sites_without_street,
        );
        counters.insert("wall_tiles_skipped".to_owned(), routes.wall_tiles_skipped);
        counters.insert("paused_plans".to_owned(), routes.paused_plans);
        counters.insert("deferred_musters".to_owned(), routes.deferred_musters);
        counters.insert("first_surveys".to_owned(), routes.first_surveys);
        counters.insert("fitted_farms".to_owned(), routes.fitted_farms);
        counters.insert("reserve_rolls".to_owned(), routes.reserve_rolls);
        counters.insert("tree_refusals".to_owned(), routes.tree_refusals);
        for (errand, [sent, refused]) in crate::game_world::economy::ERRANDS
            .into_iter()
            .zip(routes.steward_errands)
        {
            counters.insert(format!("steward_sent_{errand}"), sent);
            counters.insert(format!("steward_refused_{errand}"), refused);
        }
        for (errand, counts) in ["farm", "build"].into_iter().zip(routes.steward_refusals) {
            for (reason, count) in crate::game_world::economy::ORDER_REFUSALS
                .into_iter()
                .zip(counts)
            {
                counters.insert(format!("steward_{errand}_{reason}"), count);
            }
        }
        for (reason, count) in crate::game_world::economy::GATHER_REFUSALS
            .into_iter()
            .zip(routes.gather_refusals)
        {
            counters.insert(format!("steward_gather_{reason}"), count);
        }
        counters.insert("steward_gather_repeats".to_owned(), routes.gather_repeats);
        counters.insert("steward_gather_unsent".to_owned(), routes.unsent_gathers);
        counters.insert("closed_trees".to_owned(), routes.closed_trees);
        counters.insert("job_searches".to_owned(), routes.job_searches);
        counters.insert("job_misses".to_owned(), routes.job_misses);
        counters.insert("stray_searches".to_owned(), routes.stray_searches);
        counters.insert("stray_misses".to_owned(), routes.stray_misses);
        counters.insert("stray_tiles".to_owned(), routes.stray_tiles);
        counters.insert("stray_no_way".to_owned(), routes.stray_no_way);
        counters.insert("stray_no_room".to_owned(), routes.stray_no_room);
        counters.insert("stray_unknown".to_owned(), routes.stray_unknown);
        counters.insert("stray_repeats".to_owned(), routes.stray_repeats);
        counters.insert("town_maps".to_owned(), routes.town_maps);
        counters.insert("tree_hires".to_owned(), routes.tree_hires);
        counters.insert("wood_surveys".to_owned(), routes.wood_surveys);
        counters.insert(
            "cancelled_relocations".to_owned(),
            routes.cancelled_relocations,
        );
        counters.insert("rejoined_columns".to_owned(), routes.rejoined_columns);
        counters.insert("whole_road_columns".to_owned(), routes.whole_road_columns);
        counters.insert("kept_at_shore".to_owned(), routes.kept_at_shore);
        counters.insert("shared_retries".to_owned(), routes.shared_retries);
        counters.insert("posted_transfers".to_owned(), routes.posted_transfers);
        counters.insert("awaiting_post".to_owned(), routes.awaiting_post);
        counters.insert("overflow_places".to_owned(), self.group_work.overflowed());
        counters.insert("departure_delay".to_owned(), routes.departure_delay);
        counters.insert(
            "trip_dropoffs_passed".to_owned(),
            routes.trip_dropoffs_passed,
        );
        counters.insert("shared_prospects".to_owned(), routes.shared_prospects);
        counters.insert(
            "deferred_castle_zones".to_owned(),
            routes.deferred_castle_zones,
        );
        counters.insert("castle_watches".to_owned(), routes.castle_watches);
        counters.insert("population_stalls".to_owned(), routes.population_stalls);
        counters.insert(
            "governor_work".to_owned(),
            self.economy.offices.governor_work(),
        );
        counters.insert(
            "governor_centres_funded".to_owned(),
            self.governor_centres_funded(),
        );
        counters.insert(
            "governor_outposts_funded".to_owned(),
            self.governor_outposts_funded(),
        );
        counters.insert(
            "governor_vassals_garrisoned".to_owned(),
            self.governor_vassals_garrisoned(),
        );
        counters.insert(
            "governor_training_enabled".to_owned(),
            self.governor_training_enabled(),
        );
        counters.insert(
            "governor_training_stopped".to_owned(),
            self.governor_training_stopped(),
        );
        counters.insert("abbot_work".to_owned(), self.abbot_work());
        counters.insert(
            "kings_found".to_owned(),
            self.economy.spies.intel.kings_found,
        );
        counters.insert("spy_posts".to_owned(), self.economy.rangers.spy_posts);
        counters.insert("ranger_work".to_owned(), self.ranger_work());
        counters.insert("castle_rolls".to_owned(), routes.castle_rolls);
        counters.insert("escort_turns".to_owned(), routes.escort_turns);
        counters.insert("survey_legs".to_owned(), routes.survey_legs);
        counters.insert("column_surveys".to_owned(), routes.column_surveys);
        counters.insert("hired_workers".to_owned(), routes.hired_workers);
        counters.insert("hiring_visits".to_owned(), routes.hiring_visits);
        counters.insert("ai_road_sites".to_owned(), routes.ai_road_sites);
        counters.insert("main_road_tiles".to_owned(), routes.main_road_tiles);
        counters.insert("restored_trips".to_owned(), routes.restored_trips);
        counters.insert("arrived_workers".to_owned(), routes.arrived_workers);
        counters.insert("town_recalls".to_owned(), routes.town_recalls);
        counters.insert("scout_regions".to_owned(), routes.scout_regions);
        counters.insert("scout_rides".to_owned(), routes.scout_rides);
        counters.insert("scout_failures".to_owned(), routes.scout_failures);
        counters.insert("scout_escapes".to_owned(), routes.scout_escapes);
        counters.insert("ai_plans".to_owned(), routes.ai_plans);
        counters.insert("resuming_units".to_owned(), routes.resuming_units);
        counters.insert("reformed_units".to_owned(), routes.reformed_units);
        counters.insert("reformed_groups".to_owned(), routes.reformed_groups);
        counters.insert("route_work_restored".to_owned(), routes.route_work_restored);
        counters.insert("route_work_trip".to_owned(), routes.route_work_trip);
        counters.insert("rank_turns".to_owned(), routes.rank_turns);
        counters.insert(
            "route_work_lookahead".to_owned(),
            routes.route_work_lookahead,
        );
        counters.insert("route_work_other".to_owned(), routes.route_work_other);
        counters.insert(
            "route_work_lookahead_unwalked".to_owned(),
            routes.route_work_lookahead_unwalked,
        );

        let (held_battles, held_group_clashes) = self.held_battle_totals();
        counters.insert("held_battles".to_owned(), held_battles);
        counters.insert("held_group_clashes".to_owned(), held_group_clashes);
        counters.insert("held_waits".to_owned(), self.held_waits());
        counters.insert("held_splash_victims".to_owned(), self.held_splash_victims());

        for (reason, count) in self.group_ride_refusals() {
            counters.insert(format!("ride_refused_{reason}"), count);
        }

        let passes = self.pass_counts();
        for name in MOVER_PASSES {
            if let Some((_, count)) = passes.iter().find(|(pass, _)| *pass == name) {
                counters.insert(format!("pass_{name}"), count.visited);
            }
        }

        counters
    }
}

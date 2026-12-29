//! The post-merge test tiers: slow tests that run in their own make target and
//! are excluded from `make test-unit`. `SOURCE_QUALIFICATION` runs in
//! `make test-source-qualification`, `EXHAUSTIVE` (seed sweeps and full-axis
//! geodata round-trips) in `make test-exhaustive`.
//!
//! One list drives both sides, so a test is in exactly one run. Names are
//! nextest test names (module path inside the crate, no binary id).

/// Long-running tests and full-scale sweeps. Add a test here only with its
/// exact name; removing one returns it to `make test-unit`. The name is
/// historical. Besides offline source tests, the full-scale
/// benchmark and timing measurements live here too. Each one that asserts a
/// property, rather than only writing a report, keeps a small per-PR variant
/// elsewhere; the comment beside it names which.
pub(crate) const SOURCE_QUALIFICATION: &[&str] = &[
    // Keep seed 1 (a real obstruction regression) and the reference vs
    // hz-1 river orders in the unit job. Run all 12 seeds and all AIs here.
    "perf_scale::tests::scale_tail_movers_have_a_bounded_obstruction_budget",
    "ai_games::tests::corpus::every_corpus_entry_finishes_a_river_cut_game_with_its_own_record",
    // Long marches and large armies. Short fractional legs, forest detours,
    // small formations and cross-worker replay stay in the unit job.
    "game_world::tests::physical_movement::multi_waypoint_hundred_kilometers_finishes_in_666667_fractional_ticks",
    "game_world::tests::far_orders::a_unit_crosses_3900_tiles_and_takes_the_distant_river_gateway",
    "game_world::tests::routes::detours::an_unseen_army_on_the_nearest_shore_stands_still_when_ordered_over_the_water_again",
    "game_world::tests::formations::heaps::town::an_army_leaves_the_muster_place_of_its_town",
    "game_world::tests::routes::starvation::a_near_group_whose_search_is_restarted_every_tick_still_arrives",
    // The full distributions need all 16 or 96 starts for meaningful bounds.
    "game_world::tests::real_terrain::parity::fights::parity_3_a_fight_with_a_known_edge_does_not_depend_on_who_looks",
    "game_world::tests::real_terrain::parity::gate::parity_6_a_gate_crossing_does_not_depend_on_who_looks",
    "game_world::tests::real_terrain::parity::march::parity_1_lone_movers_off_screen_arrive_no_later",
    "source_qualification::movement::tests::continuous_source_free_run_completes_all_repeated_waypoints",
    "source_qualification::tests::orchestration::synthetic_flat_sahara_geographic_movement_exercises_full_routes_and_replay",
    "source_qualification::tests::orchestration::synthetic_flat_sahara_package_exercises_full_offline_qualification_contract",
    // 7,000 units over 160 ticks, twice, plus a timing report. These have no
    // per-PR variant: route-planning admission caps simultaneous movers near
    // 209 on a small world whatever the unit or seat count, so a cheap test
    // cannot reach the 2 * SHARD movers below which `par_map_into` is
    // sequential and worker counts cannot differ. Their cross-worker agreement
    // is therefore checked post-merge only.
    "map_store::navigation::tests::performance::large_navigation_lazy_tick_measurement",
    "map_store::navigation::tests::performance::large_navigation_static_tick_measurement",
    // 14,000 units. The cross-worker agreement is kept per-PR by
    // `game_world::tests::scale_hooks::determinism::the_late_game_replay_agrees_across_one_two_four_and_twelve_workers`.
    "game_world::economy::benchmark::tests::late_game_full_population_replays_identically_on_one_and_four_workers",
    // 14,000 units over 512 ticks with a hash comparison every 16, plus a
    // timing report. The sleep-on/off identity is kept per-PR by
    // `game_world::economy::benchmark::tests::sleep::work_sleep_replays_hash_for_hash_over_two_game_minutes`.
    "game_world::economy::benchmark::tests::sleep::work_sleep_replays_the_full_late_game_workload",
    // 511-516 s on CI (2026-11-30: a quarter of the unit job's test time, and the
    // test that outlasted the old 1200 s deadline in the killed runs): 45 game
    // minutes of a Rust AI seat through the server to a banked relic. The AI's
    // relic decisions keep per-PR tests in `aoe-ai` (`tests::relics`: a monk
    // goes to the nearest relic, a carrier to the nearest monastery, the build
    // order wants one monastery); the whole path from Castle Age to a banked
    // relic has no per-PR counterpart and runs post-merge only.
    "gameplay_match::tests::ai_seats::relics::a_castle_age_rust_ai_builds_a_monastery_and_banks_a_relic_in_skirmish",
    // 70-96 s on CI: the late-game workload (14,000 units) advanced 8 ticks. It
    // asserts that the movement tables visit no sleeping job. No per-PR test
    // keeps that count on a sleeping economy; `scale_hooks::passes::
    // the_tick_passes_count_each_tick_and_the_hash_ignores_them` only checks the
    // pass counters of a busy world.
    "game_world::tests::scale_hooks::passes::idle::movement_tables_do_not_revisit_all_jobs_in_the_late_game",
];

/// Tests that sweep all 16 seeds or prepare and round-trip the full 1024-axis
/// geodata fixtures, each over 20 s on a quiet machine. Each seed sweep keeps a
/// fast per-PR variant on two seeds in `make test-unit` (see docs/testing.md).
pub(crate) const EXHAUSTIVE: &[&str] = &[
    "overview::tests::vector_compose_tests::offline_gdal_overview_composes_typed_vectors_and_roundtrips_all_roots",
    "overview::tests::field_axes_tests::offline_field_axes_prepare_independent_canonical_pyramids",
    "overview::tests::field_axes_tests::landscape_water_and_vegetation_are_accepted_and_published_at_the_elevation_axis",
    "hyde::hyde_tests::production_archive_stream_prepares_the_independent_1024_axis",
    "landscape_patches::tests::wilder_regions_have_more_forest_and_larger_stands_on_all16_seeds",
    "landscape_patches::tests::stand_edges_do_not_align_to_chunk_cell_or_lattice_grids",
    "landscape_patches::tests::cover_follows_a_wildness_gradient_without_a_step_at_cell_borders",
    "landscape_patches::tests::openings::most_forested_country_stays_connected_open_ground_on_all16_seeds",
    "landscape_patches::tests::openings::groves_and_forests_below_the_large_radius_are_solid",
    "terrain::tests::rivers::source_river_water_never_invents_invisible_crossings",
];

/// The packages that own each tier's tests: a tier builds and runs only these.
/// A member in any other package would run in neither tier nor `make test-unit`,
/// so the tests below require every member to live in its tier's packages.
pub(crate) const SOURCE_QUALIFICATION_PACKAGES: &[&str] =
    &["aoe-harness", "aoe-server", "aoe-simulation"];
pub(crate) const EXHAUSTIVE_PACKAGES: &[&str] = &["aoe-geodata", "aoe-map"];

fn any_of(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("test(={name})"))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Nextest filterset selecting exactly the source-qualification tier.
pub(crate) fn include() -> String {
    any_of(SOURCE_QUALIFICATION)
}

/// Nextest filterset selecting exactly the exhaustive tier.
pub(crate) fn include_exhaustive() -> String {
    any_of(EXHAUSTIVE)
}

/// Nextest filterset selecting everything but the post-merge tiers.
pub(crate) fn exclude() -> String {
    format!("not ({} | {})", include(), include_exhaustive())
}

/// The coverage run's selection: the same tests `make test-unit` runs, without the
/// benchmark and timing tests, whose timings mean nothing under instrumentation.
pub(crate) fn coverage() -> String {
    format!(
        "not ({} | {} | test(/::benchmark::/) | test(/::performance::/))",
        include(),
        include_exhaustive()
    )
}

#[cfg(test)]
mod tests;

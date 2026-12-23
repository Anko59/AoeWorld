//! What the server log says about a running match.

/// A stalled player shows up in the server log: units that wait for a route,
/// the slots held, and any drift between the counters and a recount.
pub(super) fn route_scheduler(world: &aoe_simulation::GameWorld) {
    let stats = world.route_scheduler_stats();
    tracing::info!(
        tick = world.tick().0,
        planners = stats.planners,
        searches = stats.searches,
        waiting = stats.waiting_units,
        waiting_without_planner = stats.waiting_without_planner,
        waiting_players = stats.waiting_players,
        most_waiting = stats.most_waiting,
        most_waiting_player = ?stats.most_waiting_player.map(|player| player.0),
        oldest_wait_ticks = stats.oldest_wait_ticks,
        orphan_planners = stats.orphan_planners,
        oldest_waiting = stats.oldest_waiting.as_deref().unwrap_or("none"),
        cache_entries = world.navigation_cache_usage().entries,
        units = world.units().count(),
        metrics = %stats.metrics,
        attribution = %crate::gameplay_match::routes::attribution_json(&stats.metrics.attribution),
        "route scheduler"
    );
    if let Some(error) = world.route_accounting_error() {
        tracing::warn!(%error, "route scheduler");
    }
}

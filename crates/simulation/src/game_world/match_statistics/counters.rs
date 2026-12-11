//! Named cumulative engine counters, exposed for observation only.
//! Adding a counter takes one line here and one row in `gates/benchmark/rows.json`.
use crate::GameWorld;
use std::collections::BTreeMap;

/// The mover and ride passes exposed as `pass_<name>` (`route_scheduler/passes.rs`).
const MOVER_PASSES: [&str; 8] = [
    "carrier_steps_riding",
    "carrier_steps_other",
    "lone_steps_seen",
    "lone_steps_unseen",
    "park_visits",
    "lone_ride_visits",
    "rider_groups_placed_plain",
    "rider_groups_placed_attack",
];

impl GameWorld {
    /// Cumulative engine counters since this world was made or loaded.
    pub fn counters(&self) -> BTreeMap<String, u64> {
        let mut counters = BTreeMap::new();
        counters.insert(
            "formations_parked".to_owned(),
            self.formations_parked_total(),
        );
        counters.insert("movers_visited".to_owned(), self.movement_visits());
        counters.insert("groups_visited".to_owned(), self.group_visits());
        counters.insert("members_steered".to_owned(), self.members_steered());
        let skipped = self
            .passes
            .visited(crate::game_world::Pass::ClashLooksSkipped);
        counters.insert("clash_looks_skipped".to_owned(), skipped);
        counters.insert("clash_searches".to_owned(), self.combat.held.clash_searches);
        let routes = &self.route_metrics;
        counters.insert("route_work_restored".to_owned(), routes.route_work_restored);
        counters.insert("route_work_trip".to_owned(), routes.route_work_trip);
        counters.insert(
            "route_work_lookahead".to_owned(),
            routes.route_work_lookahead,
        );
        counters.insert("route_work_other".to_owned(), routes.route_work_other);
        counters.insert(
            "route_work_lookahead_unwalked".to_owned(),
            routes.route_work_lookahead_unwalked,
        );
        counters.insert(
            "route_work_lookahead_guided".to_owned(),
            routes.route_work_lookahead_guided,
        );
        counters.insert(
            "route_guide_descent_steps".to_owned(),
            routes.route_guide_descent_steps,
        );

        let (held_battles, held_group_clashes) = self.held_battle_totals();
        counters.insert("held_battles".to_owned(), held_battles);
        counters.insert("held_group_clashes".to_owned(), held_group_clashes);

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

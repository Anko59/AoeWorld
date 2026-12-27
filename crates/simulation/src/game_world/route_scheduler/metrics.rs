//! Cumulative route-demand counters (diagnostics only: never hashed, never
//! read by the simulation). The server logs them with the scheduler line so
//! demand can be compared with throughput in a live match.
use crate::GameWorld;
use std::fmt;

/// Work buckets: below 256, 1 Ki, 4 Ki, 16 Ki, 64 Ki, 256 Ki, and above.
pub(crate) const WORK_BUCKETS: usize = 7;

fn bucket(work: u32) -> usize {
    match work {
        0..256 => 0,
        256..1_024 => 1,
        1_024..4_096 => 2,
        4_096..16_384 => 3,
        16_384..65_536 => 4,
        65_536..262_144 => 5,
        _ => 6,
    }
}

/// Distance buckets (Chebyshev tiles): up to 4, 16, 64, 256, and above.
fn distance_bucket(tiles: i32) -> usize {
    match tiles {
        ..=4 => 0,
        5..=16 => 1,
        17..=64 => 2,
        65..=256 => 3,
        _ => 4,
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RouteMetrics {
    pub(crate) collective_turns: u64,
    pub(crate) sector_looks: u64,
    pub(crate) sector_support: u64,
    pub(crate) local_starts: u64,
    /// Ship routes that turn round land on the way.
    pub(crate) ship_courses: u64,
    pub(crate) field_steps: u64,
    /// Volleys shot by towers, Castles and Town Centers.
    pub(crate) building_volleys: u64,
    pub(crate) outpost_rallies: u64,
    pub(crate) outpost_relays: u64,
    pub(crate) outpost_turns: u64,
    pub(crate) held_approaches: u64,
    pub(crate) buildings_passed: u64,
    pub(crate) commute_starts: u64,
    pub(crate) commute_arrivals: u64,
    pub(crate) commute_fallbacks: u64,
    pub(crate) strategic_legs: u64,
    /// Sites found to have no builder who can walk to them.
    pub(crate) sites_cut_off: u64,
    /// Towers and gates a Vassal gave up for now: a foreign unit stands there.
    pub(crate) sites_occupied: u64,
    pub(crate) crew_searches: u64,
    /// Finished buildings deleted by their owner.
    pub(crate) buildings_pulled_down: u64,
    pub(crate) builders_carried_on: u64,
    /// Turns a body stayed on a foundation because it found no way off.
    pub(crate) no_way_off_foundation: u64,
    pub(crate) idle_hands_sent: u64,
    /// Stewards' builders walking back after a foundation outside the domain.
    pub(crate) loaned_builders_returned: u64,
    pub(crate) steward_places_kept: u64,
    /// Sites with nobody free near them that the Vassal of the land took over.
    pub(crate) sites_to_vassal: u64,
    /// Planned Vassal bridges dropped for one already standing beside them.
    pub(crate) bridges_reused: u64,
    pub(crate) column_proposals: u64,
    pub(crate) radial_visits: u64,
    pub(crate) field_rallies: u64,
    /// Fighters held up behind others who took an enemy they could walk up to.
    pub(crate) fighters_turned: u64,
    /// Soldiers trained by orders to raise an army.
    pub(crate) army_soldiers: u64,
    pub(crate) town_recesses: u64,
    pub(crate) woodlot_returns: u64,
    pub(crate) distant_timber: u64,
    pub(crate) woodlot_paid: u64,
    pub(crate) fields_prepaid: u64,
    pub(crate) fields_left: u64,
    pub(crate) labour_neighbours: u64,
    pub(crate) labour_rounds: u64,
    pub(crate) labour_wakes: u64,
    pub(crate) office_villagers_lost: u64,
    pub(crate) office_sorties: u64,
    pub(crate) labour_waits: u64,
    pub(crate) paused_sites: u64,
    /// Foundations ordered against another building that blocks the way.
    pub(crate) sites_without_street: u64,
    /// Tiles of accepted wall lines where no piece fitted.
    pub(crate) wall_tiles_skipped: u64,
    pub(crate) paused_plans: u64,
    pub(crate) deferred_musters: u64,
    pub(crate) first_surveys: u64,
    pub(crate) fitted_farms: u64,
    pub(crate) reserve_rolls: u64,
    pub(crate) tree_refusals: u64,
    /// Orders of the Stewards by errand (`ERRANDS`): sent, and refused.
    pub(crate) steward_errands: [[u64; 2]; 6],
    /// Refused Farm orders and orders for a building by reason (`ORDER_REFUSALS`).
    pub(crate) steward_refusals: [[u64; 4]; 2],
    /// Their refused gather orders by reason (`GATHER_REFUSALS`), and those
    /// that repeat a refusal of the same villager at the same node.
    pub(crate) gather_refusals: [u64; 5],
    pub(crate) gather_repeats: u64,
    /// Such orders not sent: the town had asked, and no way leads there.
    pub(crate) unsent_gathers: u64,
    /// Trees and mines without a way from the town, left out of its list.
    pub(crate) closed_trees: u64,
    /// Full job searches for an idle villager, and those that found nothing.
    pub(crate) job_searches: u64,
    pub(crate) job_misses: u64,
    /// Searches for a town for a villager idle outside every one, those that
    /// found none, and the maps of all towns built to tell who stands outside.
    pub(crate) stray_searches: u64,
    pub(crate) stray_misses: u64,
    /// Tiles those searches tried to walk to.
    pub(crate) stray_tiles: u64,
    /// Why they found none: no walk to a town with room, no town with room, or
    /// the way not known yet; and those that repeat a miss of the same villager.
    pub(crate) stray_no_way: u64,
    pub(crate) stray_no_room: u64,
    pub(crate) stray_unknown: u64,
    pub(crate) stray_repeats: u64,
    pub(crate) town_maps: u64,
    pub(crate) tree_hires: u64,
    pub(crate) wood_surveys: u64,
    pub(crate) cancelled_relocations: u64,
    pub(crate) rejoined_columns: u64,
    pub(crate) whole_road_columns: u64,
    /// Soldiers left where they stood: nearer their goal is no ground.
    pub(crate) kept_at_shore: u64,
    pub(crate) shared_retries: u64,
    pub(crate) posted_transfers: u64,
    pub(crate) awaiting_post: u64,
    pub(crate) departure_delay: u64,
    pub(crate) shared_prospects: u64,
    pub(crate) deferred_castle_zones: u64,
    pub(crate) castle_watches: u64,
    /// Training queues put to sleep at the population cap, plus Steward Town
    /// Center turns that found the cap full.
    pub(crate) population_stalls: u64,
    pub(crate) castle_rolls: u64,
    pub(crate) escort_turns: u64,
    pub(crate) survey_legs: u64,
    pub(crate) column_surveys: u64,
    pub(crate) hired_workers: u64,
    pub(crate) hiring_visits: u64,
    pub(crate) ai_road_sites: u64,
    /// Tiles of road placed between the towns of one player.
    pub(crate) main_road_tiles: u64,
    pub(crate) restored_trips: u64,
    pub(crate) town_recalls: u64,
    /// Regions read by scouts choosing where to ride, and the rides they chose.
    pub(crate) scout_regions: u64,
    pub(crate) scout_rides: u64,
    /// Rides given up, and hits that sent a scout elsewhere.
    pub(crate) scout_failures: u64,
    pub(crate) scout_escapes: u64,
    /// Idle villagers outside every domain taken in by their nearest Steward.
    pub(crate) steward_strays_adopted: u64,
    /// Scheduled growth steps postponed because the site or its neighbours were occupied.
    pub(crate) regrowth_deferred: u64,
    pub(crate) ai_plans: u64,
    pub(crate) resuming_units: u64,
    pub(crate) reformed_units: u64,
    pub(crate) reformed_groups: u64,
    /// Orders that reached route planning.
    pub orders: u64,
    /// Fresh route planners that performed work; excludes continuations and cache hits.
    pub searches_started: u64,
    /// Actual member visits, path operations and collision cell/body/tile probes.
    /// Diagnostic only; include parallel proposals and ordered fallback work.
    pub group_member_work: u64,
    pub group_path_work: u64,
    pub group_path_writes: u64,
    pub group_collision_work: u64,
    /// Orders answered when issued (path, cache or fast local search).
    pub solved_at_issue: u64,
    pub cache_hits: u64,
    pub fast_path: u64,
    /// Orders that had to wait for the fair pass, by straight distance.
    pub deferred_by_distance: [u64; 5],
    /// Work spent: at issue, in the fair pass, and planning ahead.
    pub issue_work: u64,
    pub fair_work: u64,
    pub lookahead_work: u64,
    pub route_work_restored: u64,
    pub route_work_trip: u64,
    pub(crate) rank_turns: u64,
    pub route_work_lookahead: u64,
    pub route_work_other: u64,
    pub route_work_lookahead_unwalked: u64,
    pub(crate) issuing_trip: bool,
    /// Searches that found their first leg, by the work it took.
    pub found: [u64; WORK_BUCKETS],
    /// Searches that ended without a route, by the work they spent.
    pub failed: [u64; WORK_BUCKETS],
    /// Near searches answered as disconnected by the region layer.
    pub stuck: u64,
    /// Orders ended by the bound on their wait for an answer.
    pub expired: u64,
    /// Near routes given up on for the closest reachable tile.
    pub approached: u64,
    /// The latest searches that ended stuck or needed 64 Ki work or more.
    pub samples: std::collections::VecDeque<String>,
    /// Work and outcomes by category, distance and caller (`attribution`).
    pub attribution: super::attribution::RouteAttribution,
    /// The call site of the order being planned now.
    pub(crate) caller: super::attribution::Caller,
}

impl RouteMetrics {
    pub(crate) fn sample(
        &mut self,
        what: &str,
        kind: crate::UnitKind,
        planner: &aoe_map::RoutePlanner,
    ) {
        if self.samples.len() >= 8 {
            self.samples.pop_front();
        }
        let (o, d) = (planner.origin(), planner.destination());
        let area = planner.explored_area();
        self.samples.push_back(format!(
            "{what} {kind:?} ({},{})->({},{}) work {} area {}x{} certified {:?}",
            o.x,
            o.y,
            d.x,
            d.y,
            planner.work(),
            area.max.x - area.min.x,
            area.max.y - area.min.y,
            planner.certified_destination()
        ));
    }

    pub(crate) fn found(&mut self, work: u32) {
        self.found[bucket(work)] += 1;
    }

    pub(crate) fn failed(&mut self, work: u32) {
        self.failed[bucket(work)] += 1;
    }

    pub(crate) fn deferred(&mut self, from: aoe_core::TileCoord, to: aoe_core::TileCoord) {
        let tiles = (from.x - to.x).abs().max((from.y - to.y).abs());
        self.deferred_by_distance[distance_bucket(tiles)] += 1;
    }
}

impl fmt::Display for RouteMetrics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "orders={} starts={} group_members={} group_path={} group_path_writes={} group_collision={} at_issue={} cache_hits={} fast={} deferred={:?} \
             work issue={} fair={} ahead={} found={:?} failed={:?} stuck={} expired={} approached={} \
             samples={:?}",
            self.orders,
            self.searches_started,
            self.group_member_work,
            self.group_path_work,
            self.group_path_writes,
            self.group_collision_work,
            self.solved_at_issue,
            self.cache_hits,
            self.fast_path,
            self.deferred_by_distance,
            self.issue_work,
            self.fair_work,
            self.lookahead_work,
            self.found,
            self.failed,
            self.stuck,
            self.expired,
            self.approached,
            self.samples,
        )
    }
}

/// Environment-owned timing observer; measurements never enter replay state.
pub trait PlanningProbe: std::fmt::Debug + Send + Sync {
    fn begin(&self);
    fn end(&self);
    /// Optional inclusive movement spans. The adapter owns clocks and storage.
    fn movement_span(&self, _name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        None
    }
    /// Whether to time the per-unit and per-query spans of movement (a body
    /// sweep, a relocation, a sidestep). Each costs an allocation and two
    /// clock reads on the hottest paths: a live server leaves them off.
    fn fine_spans(&self) -> bool {
        true
    }
    /// Optional work census. Counts are adapter-owned and never canonical.
    fn movement_count(&self, _name: &'static str, _count: usize) {}
    /// Request extra geometric queries for the diagnostic apply census.
    /// Timing observers do not need these body and static-clearance proofs.
    fn movement_census_enabled(&self) -> bool {
        false
    }
    fn cache_span(&self) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        None
    }
}

/// Names of the route-planning spans given to `PlanningProbe::movement_span`:
/// the whole fair pass (with its bookkeeping), the fast attempts, the fair
/// searches, and planning ahead. Each is inclusive of the planner's own phases.
/// The rest split a real tick's movement: the parallel proposals, the groups,
/// and the attack searches that run on the tick thread. The index span
/// measures presence-bucket relocation, not spatial queries.
pub const PLANNING_SPANS: [&str; 22] = [
    "plan_serve",
    "plan_fast",
    "plan_fair",
    "plan_ahead",
    "propose",
    "apply_loop",
    "vision_flush",
    "group_prepare",
    "group_propose",
    "group_apply",
    "attack_position_search",
    "index_chunks",
    "ride_verdicts",
    "ride_place",
    "ride_doze",
    "columns",
    "columns_assemble",
    "columns_look",
    "columns_propose",
    "columns_apply",
    "engage_look",
    "engage_resume",
];

/// Spans inside `columns_look` and `columns_apply`, timed in a headless game
/// and never on a live server.
pub const COLUMN_SPANS: [&str; 6] = [
    "columns_look_act",
    "columns_settle",
    "columns_place",
    "columns_track",
    "columns_doze",
    "columns_see",
];

/// Spans of the spacing phase, timed in a headless game and never on a live
/// server. `spacing_decide` holds the next two, summed over the workers.
pub const SPACING_SPANS: [&str; 9] = [
    "spacing_ships",
    "spacing_orders",
    "spacing_woken",
    "spacing_rounds",
    "spacing_decide",
    "spacing_gatherers",
    "spacing_idle",
    "spacing_step",
    "spacing_relics",
];

/// Spans inside the gathering phase, timed in a headless game and never on a
/// live server. `gather_step` holds the next two; `gather_return` also runs
/// when an order sends a villager to deliver.
pub const GATHER_SPANS: [&str; 7] = [
    "gather_wake",
    "gather_refine",
    "gather_remote",
    "gather_step",
    "gather_failed",
    "gather_return",
    "gather_opened",
];

impl GameWorld {
    /// A planning span of the riding groups' steps in `advance_formations`.
    pub(crate) fn ride_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        self.part_span(name)
    }

    /// A span of one part of a phase (`COMBAT_SPANS`, `GATHER_SPANS`, `SPACING_SPANS`).
    pub(crate) fn part_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        self.planning_probe
            .as_ref()
            .and_then(|p| p.movement_span(name))
    }
}

pub(crate) struct PlanningMeasurement<'a>(pub(crate) &'a dyn PlanningProbe);
impl Drop for PlanningMeasurement<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Shared by parallel movement readers and their polylines. Never hashed or
/// consulted by movement decisions. Each worker adds to its own cache line:
/// a single shared counter took about 300,000 contended writes a tick and made
/// the parallel proposals take turns on it. Addition is independent of order.
#[derive(Debug, Default)]
pub(crate) struct GroupWork {
    shards: [GroupWorkShard; 16],
}

#[derive(Debug, Default)]
#[repr(align(64))]
struct GroupWorkShard {
    members: std::sync::atomic::AtomicU64,
    path: std::sync::atomic::AtomicU64,
    path_writes: std::sync::atomic::AtomicU64,
    collision: std::sync::atomic::AtomicU64,
    overflow: std::sync::atomic::AtomicU64,
}

impl GroupWork {
    fn shard(&self) -> &GroupWorkShard {
        &self.shards[crate::game_world::parallel::worker_slot() % self.shards.len()]
    }
    pub(crate) fn members(&self, count: u64) {
        self.shard()
            .members
            .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn path(&self, count: u64) {
        self.shard()
            .path
            .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    }
    /// Members given open ground near the goal, their own place being unusable.
    pub(crate) fn overflow(&self, count: u64) {
        self.shard()
            .overflow
            .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn overflowed(&self) -> u64 {
        let load = |s: &GroupWorkShard| s.overflow.load(std::sync::atomic::Ordering::Relaxed);
        self.shards.iter().map(load).sum()
    }
    pub(crate) fn path_write(&self) {
        self.shard()
            .path_writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn collision(&self, count: u64) {
        if self.collision_enabled() {
            self.shard()
                .collision
                .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
        }
    }
    pub(crate) fn snapshot(&self, metrics: &mut RouteMetrics) {
        use std::sync::atomic::Ordering::Relaxed;
        let total = |field: fn(&GroupWorkShard) -> &std::sync::atomic::AtomicU64| {
            self.shards.iter().map(|s| field(s).load(Relaxed)).sum()
        };
        metrics.group_member_work = total(|s| &s.members);
        metrics.group_path_work = total(|s| &s.path);
        metrics.group_path_writes = total(|s| &s.path_writes);
        metrics.group_collision_work = total(|s| &s.collision);
    }
}

#[cfg(not(test))]
impl GroupWork {
    #[inline(always)]
    fn collision_enabled(&self) -> bool {
        true
    }
}

#[cfg(test)]
thread_local! {
    static ORACLE_COLLISIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
impl GroupWork {
    fn collision_enabled(&self) -> bool {
        !ORACLE_COLLISIONS.get()
    }

    /// Reference validation is not engine work; nested scopes and unwinding
    /// restore accounting before the next mover on this worker.
    pub(crate) fn unmeasured<R>(f: impl FnOnce() -> R) -> R {
        ORACLE_COLLISIONS.with(|flag| {
            struct Restore<'a>(&'a std::cell::Cell<bool>, bool);
            impl Drop for Restore<'_> {
                fn drop(&mut self) {
                    self.0.set(self.1);
                }
            }
            let _restore = Restore(flag, flag.replace(true));
            f()
        })
    }
}

#[cfg(test)]
mod tests;

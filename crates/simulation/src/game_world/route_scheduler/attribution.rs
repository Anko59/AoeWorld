//! Who spends route work and how it ends (diagnostics only: never hashed,
//! never read by the simulation). The cumulative scheduler counters say the
//! fair budget is saturated; these split work and outcomes by unit category
//! and straight distance, name the call sites whose searches fail, and count
//! formation orders ended by the wait bound apart from single units.
mod lookahead;
pub(crate) use lookahead::LookaheadWork;

use super::RouteMetrics;
use crate::{GameWorld, OrderIssuer, UnitKind};
use aoe_core::{PlayerId, TileCoord};
use std::collections::BTreeMap;
use std::panic::Location;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum RouteWorkKind {
    Restored,
    Trip,
    #[default]
    Other,
}

impl RouteMetrics {
    pub(crate) fn count_order_work(&mut self, kind: RouteWorkKind, work: u32) {
        let counter = match kind {
            RouteWorkKind::Restored => &mut self.route_work_restored,
            RouteWorkKind::Trip => &mut self.route_work_trip,
            RouteWorkKind::Other => &mut self.route_work_other,
        };
        *counter += u64::from(work);
    }
}

/// Unit categories of a route: villager, soldier, siege, ship.
pub const ROUTE_CATEGORIES: [&str; 4] = ["villager", "soldier", "siege", "ship"];
/// Straight (Chebyshev) distance classes: up to 64, 256, 1,024 tiles, and above.
pub const ROUTE_DISTANCES: [&str; 4] = ["near", "mid", "far", "very_far"];
/// Why a search ended without a route.
pub const ROUTE_FAILURES: [&str; 5] = [
    "unreachable",
    "invalid_destination",
    "search_limit",
    "work_bound",
    "other",
];

fn category(kind: UnitKind) -> usize {
    if kind.is_naval() {
        3
    } else if matches!(
        kind,
        UnitKind::Villager
            | UnitKind::Vassal
            | UnitKind::Steward
            | UnitKind::Governor
            | UnitKind::Abbot
            | UnitKind::Ranger
            | UnitKind::Captain
            | UnitKind::Merchant
            | UnitKind::Pioneer
            | UnitKind::Chancellor
            | UnitKind::Marshal
            | UnitKind::Admiral
            | UnitKind::Spymaster
            | UnitKind::HighChaplain
            | UnitKind::MasterOfCoin
    ) {
        0
    } else if kind.is_siege() {
        2
    } else {
        1
    }
}

fn distance(from: TileCoord, to: TileCoord) -> usize {
    match (from.x - to.x).abs().max((from.y - to.y).abs()) {
        ..=64 => 0,
        65..=256 => 1,
        257..=1_024 => 2,
        _ => 3,
    }
}

/// One cell of the category-by-distance table.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RouteClass {
    pub orders: u64,
    pub issue_work: u64,
    pub fair_work: u64,
    pub lookahead_work: u64,
    pub found: u64,
    pub failed: u64,
    /// Failed searches that spent 1,024 to 4,095 work.
    pub failed_1_4ki: u64,
    pub failed_work: u64,
    pub expired: u64,
}

/// Search outcomes of one call site (`file:line` of the order's origin).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RouteCaller {
    pub orders: u64,
    pub found: u64,
    pub found_work: u64,
    pub failed: u64,
    pub failed_1_4ki: u64,
    pub failed_work: u64,
    /// Work of every failed search, by `ROUTE_FAILURES`.
    pub failed_work_by_reason: [u64; 5],
    /// By `ROUTE_FAILURES`, failures of 1 to 4 Ki work only.
    pub reasons_1_4ki: [u64; 5],
    /// By `ROUTE_CATEGORIES`, failures of 1 to 4 Ki work only.
    pub categories_1_4ki: [u64; 4],
    /// Answered from the route cache as unreachable or invalid (no work).
    pub cached_failures: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RouteAttribution {
    /// `[category][distance]`.
    pub classes: [[RouteClass; 4]; 4],
    pub callers: BTreeMap<String, RouteCaller>,
    /// Poll work keyed by the requested destination's navigation chunk.
    pub destination_work: BTreeMap<(i32, i32), u64>,
    failures_by_issuer: [u64; 9],
    /// Formation orders (the carrier's wait) ended by the wait bound, and the
    /// members they took with them; single units ended by it.
    pub group_orders_expired: u64,
    pub group_members_expired: u64,
    pub single_expired: u64,
    /// Formation orders whose carrier's search failed after issue.
    pub group_orders_failed: u64,
    /// Of those: re-planned from the anchor (a load-dependent failure), or
    /// the carrier stopped and the group left to its members' recovery.
    pub group_replans: u64,
    /// Carrier search failures by `ROUTE_FAILURES`.
    pub group_failures: [u64; 5],
    pub group_carriers_stopped: u64,
    /// Of those: proven unreachable, the group's next leg goes to the
    /// reachable tile nearest the destination instead.
    pub group_stopped_short: u64,
    /// Formation orders ended because their near search exceeded its work bound.
    pub group_ends_exhausted: u64,
    /// Formation orders refused at issue, and fallen members left out of one.
    pub group_orders_rejected: u64,
    pub group_members_left_out: u64,
    /// Formation orders found / failed / waiting at issue.
    pub group_orders: u64,
    /// Expired orders that held no search.
    pub expired_without_planner: u64,
    /// Formation carriers whose far wait was renewed instead of ending the group.
    pub group_wait_renewals: u64,
    /// Work spent from the reserved far formation pool.
    pub group_pool_work: u64,
    /// The latest 1 to 4 Ki failures: caller, kind, ends, reason, work.
    pub samples: std::collections::VecDeque<String>,
    /// The latest failures of 16 Ki work or more, as `samples` writes them: what the costly
    /// failed searches were looking for.
    pub large_samples: std::collections::VecDeque<String>,
}

/// Where a search came from, for the per-caller table.
pub(crate) type Caller = Option<&'static Location<'static>>;

fn caller_key(caller: Caller) -> String {
    caller.map_or_else(
        || "unknown".to_owned(),
        |at| {
            let file = at.file().rsplit("src/").next().unwrap_or(at.file());
            format!("{file}:{}", at.line())
        },
    )
}

impl GameWorld {
    /// Terminal route failures by issuing authority. Restored searches have
    /// no original issuer and are counted separately.
    pub fn order_route_failures(&self) -> [(&'static str, u64); 9] {
        let names = [
            "player",
            "python_ai",
            "auto_scout",
            "steward",
            "vassal",
            "general",
            "rally_automation",
            "rust_ai",
            "unattributed",
        ];
        std::array::from_fn(|i| {
            (
                names[i],
                self.route_metrics.attribution.failures_by_issuer[i],
            )
        })
    }

    pub(crate) fn current_route_work_kind(&self) -> RouteWorkKind {
        if self.order_diagnostics.restoring_jobs {
            RouteWorkKind::Restored
        } else if self.route_metrics.issuing_trip {
            RouteWorkKind::Trip
        } else {
            RouteWorkKind::Other
        }
    }

    pub(crate) fn current_route_issuer(&self) -> Option<OrderIssuer> {
        (!self.order_diagnostics.restoring_jobs).then_some(self.order_diagnostics.issuer)
    }
}

impl RouteAttribution {
    fn class(&mut self, kind: UnitKind, from: TileCoord, to: TileCoord) -> &mut RouteClass {
        &mut self.classes[category(kind)][distance(from, to)]
    }

    pub(crate) fn order(&mut self, kind: UnitKind, from: TileCoord, to: TileCoord, at: Caller) {
        self.class(kind, from, to).orders += 1;
        self.callers.entry(caller_key(at)).or_default().orders += 1;
    }

    pub(crate) fn work(
        &mut self,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
        fair: u8,
        w: u32,
    ) {
        let work = u64::from(w);
        if work != 0 {
            let side = aoe_map::CHUNK_TILES;
            let chunk = (to.x.div_euclid(side), to.y.div_euclid(side));
            *self.destination_work.entry(chunk).or_default() += work;
        }
        let class = self.class(kind, from, to);
        match fair {
            0 => class.issue_work += work,
            1 => class.fair_work += work,
            _ => class.lookahead_work += work,
        }
    }

    pub(crate) fn found(&mut self, kind: UnitKind, from: TileCoord, to: TileCoord) {
        self.class(kind, from, to).found += 1;
    }

    pub(crate) fn caller_found(&mut self, at: Caller, work: u32) {
        let caller = self.callers.entry(caller_key(at)).or_default();
        caller.found += 1;
        caller.found_work += u64::from(work);
    }

    pub(crate) fn cached_failure(&mut self, at: Caller) {
        self.callers
            .entry(caller_key(at))
            .or_default()
            .cached_failures += 1;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn failed(
        &mut self,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
        work: u32,
        reason: usize,
        at: Caller,
        issuer: Option<OrderIssuer>,
    ) {
        self.failures_by_issuer[issuer.map_or(8, |source| source as usize)] += 1;
        let small = (1_024..4_096).contains(&work);
        let class = self.class(kind, from, to);
        class.failed += 1;
        class.failed_work += u64::from(work);
        class.failed_1_4ki += u64::from(small);
        let key = caller_key(at);
        let caller = self.callers.entry(key.clone()).or_default();
        caller.failed += 1;
        caller.failed_work += u64::from(work);
        caller.failed_work_by_reason[reason.min(4)] += u64::from(work);
        if work >= 16_384 {
            if self.large_samples.len() >= 8 {
                self.large_samples.pop_front();
            }
            self.large_samples.push_back(format!(
                "{key} {kind:?} ({},{})->({},{}) {} work {work}",
                from.x,
                from.y,
                to.x,
                to.y,
                ROUTE_FAILURES[reason.min(4)]
            ));
        }
        if small {
            caller.failed_1_4ki += 1;
            caller.reasons_1_4ki[reason.min(4)] += 1;
            caller.categories_1_4ki[category(kind)] += 1;
            if self.samples.len() >= 8 {
                self.samples.pop_front();
            }
            self.samples.push_back(format!(
                "{key} {kind:?} ({},{})->({},{}) {} work {work}",
                from.x,
                from.y,
                to.x,
                to.y,
                ROUTE_FAILURES[reason.min(4)]
            ));
        }
    }

    pub(crate) fn expired(&mut self, kind: UnitKind, from: TileCoord, to: TileCoord) {
        self.class(kind, from, to).expired += 1;
    }
}

/// The failure reason index of a planner poll that ended without a route.
pub(crate) fn failure_reason(poll: &aoe_map::RoutePlannerPoll) -> usize {
    use aoe_map::RoutePlannerPoll as P;
    match poll {
        P::Unreachable => 0,
        P::InvalidDestination => 1,
        P::SearchLimit | P::Complete => 2,
        _ => 4,
    }
}

/// Lab: who is refused an order again and again.
static REFUSED: std::sync::Mutex<(u64, BTreeMap<String, u64>)> =
    std::sync::Mutex::new((0, BTreeMap::new()));

pub(crate) fn lab_refused(tick: u64, who: String, trip: &str) {
    let Ok(mut held) = REFUSED.lock() else {
        return;
    };
    held.0 += 1;
    *held.1.entry(format!("who {who}")).or_default() += 1;
    *held.1.entry(format!("trip {who} {trip}")).or_default() += 1;
    let total = held.0;
    if !total.is_multiple_of(if total < 2_000 { 250 } else { 2_000 }) {
        return;
    }
    for (what, most) in [("who", 10), ("trip", 12)] {
        let mut rows: Vec<_> = held.1.iter().filter(|(k, _)| k.starts_with(what)).collect();
        rows.sort_by_key(|(k, n)| (std::cmp::Reverse(**n), (*k).clone()));
        for (key, n) in rows.into_iter().take(most) {
            eprintln!("lab refused {total} tick {tick}: {n} {key}");
        }
    }
}

pub(crate) fn lab_who(
    at: Caller,
    issuer: Option<OrderIssuer>,
    kind: UnitKind,
    player: PlayerId,
) -> String {
    let issuer = issuer.map_or(8, |source| source as usize);
    format!("{} issuer {issuer} {kind:?} {player:?}", caller_key(at))
}

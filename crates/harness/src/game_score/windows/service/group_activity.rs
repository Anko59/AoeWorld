use super::*;

/// The growth of every engine counter between two samples (a counter new at the end grew from 0).
pub(super) fn counters_between(first: &Sample, last: &Sample) -> BTreeMap<String, u64> {
    last.counters
        .iter()
        .map(|(name, &total)| {
            let before = first.counters.get(name).copied().unwrap_or(0);
            (name.clone(), grew(before, total))
        })
        .collect()
}

pub(super) fn routes_between(a: &RouteTotals, b: &RouteTotals) -> RouteTotals {
    RouteTotals {
        orders: grew(a.orders, b.orders),
        searches_started: grew(a.searches_started, b.searches_started),
        solved_at_issue: grew(a.solved_at_issue, b.solved_at_issue),
        cache_hits: grew(a.cache_hits, b.cache_hits),
        stuck: grew(a.stuck, b.stuck),
        expired: grew(a.expired, b.expired),
        approached: grew(a.approached, b.approached),
        failed: std::array::from_fn(|kind| grew(a.failed[kind], b.failed[kind])),
        failed_work: std::array::from_fn(|kind| grew(a.failed_work[kind], b.failed_work[kind])),
    }
}

pub(super) fn issuer_between(a: &IssuerTotals, b: &IssuerTotals) -> IssuerTotals {
    IssuerTotals {
        decisions: grew(a.decisions, b.decisions),
        orders: grew(a.orders, b.orders),
        accepted: grew(a.accepted, b.accepted),
        route_searches: grew(a.route_searches, b.route_searches),
    }
}

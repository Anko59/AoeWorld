//! Route planning in a window: searches, waits and who wasted search work.
use super::*;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::game_score) struct Planning {
    pub route_orders: u64,
    pub route_searches: u64,
    pub solved_when_given: u64,
    pub cache_hits: u64,
    pub stuck: u64,
    pub expired: u64,
    pub approached: u64,
    /// Movers waiting for a route, at the end and the most at a sample.
    pub waiting_end: u64,
    pub waiting_peak: u64,
    /// The 95th percentile of their wait so far (ticks), at the end and the
    /// worst at a sample; and the longest single wait at a sample.
    pub wait_p95_ticks_end: u64,
    pub wait_p95_ticks_peak: u64,
    pub oldest_wait_ticks_peak: u64,
    /// Route searches that ended without a route, and the search nodes they spent: wasted route
    /// work, in all and by the kind of unit that asked.
    pub failed_searches: u64,
    pub failed_search_work: u64,
    pub failed_search_work_by_kind: ByKind,
    /// The call sites and failure reasons (`file:line reason`) whose failed routes spent the
    /// most search work in the window (at most `CALLERS`), to name who asks for what and why.
    pub failed_search_work_by_caller: BTreeMap<String, u64>,
    /// The latest searches that failed after 16 Ki work or more, at the window's end: what the
    /// costly failures were looking for.
    #[serde(default)]
    pub failed_route_samples: Vec<String>,
    /// Steps of unseen soldiers alone, in a group, in an attack-moving group (issue 1370 B3).
    pub unwatched_soldier_steps_alone: u64,
    pub unwatched_soldier_steps_group: u64,
    pub unwatched_soldier_steps_attack_move: u64,
}

/// How many call sites `Planning::failed_search_work_by_caller` keeps.
const CALLERS: usize = 8;

/// The `CALLERS` call sites whose failed work grew most from `first` to `last`.
pub(super) fn top_callers(
    first: &BTreeMap<String, u64>,
    last: &BTreeMap<String, u64>,
) -> BTreeMap<String, u64> {
    let mut grown: Vec<(&String, u64)> = last
        .iter()
        .map(|(at, &work)| (at, work.saturating_sub(first.get(at).copied().unwrap_or(0))))
        .filter(|&(_, work)| work > 0)
        .collect();
    grown.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    grown
        .into_iter()
        .take(CALLERS)
        .map(|(at, work)| (at.clone(), work))
        .collect()
}

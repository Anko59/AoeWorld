//! The worst ticks of the scouts in a window: a mean hides many that search at once.
use crate::game_score::counters::TickRow;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Scouts {
    /// The most that searched for a goal in one tick, and the most regions read in one.
    pub searching_peak: u64,
    pub regions_peak: u64,
    /// The ticks the longest search took.
    pub longest_search_ticks: u64,
}

impl Scouts {
    pub(super) fn of(rows: &[TickRow]) -> Self {
        let peak = |at: usize| rows.iter().map(|row| row.scouts[at]).max().unwrap_or(0);
        Self {
            searching_peak: peak(0),
            regions_peak: peak(1),
            longest_search_ticks: peak(2),
        }
    }
}

use crate::game_score::{choke::ChokeTotals, counters::TickRow};
use serde::{Deserialize, Serialize};

/// The fight of the `battle` scenario, two armies that meet at the choke.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Battle {
    /// The tick of the first hit in the window.
    pub first_blow_tick: Option<u64>,
    /// Units that struck or were struck for the first time in the window, and units that had done
    /// neither by its end: they only queued behind.
    pub fought: u64,
    pub queued: u64,
    /// The first tick in the window with no unit of one army left alive, if there was one.
    pub fight_ended_tick: Option<u64>,
    /// The share of each army still alive at the end of the window, in parts per thousand.
    pub alive_seat_0_permille: u64,
    pub alive_seat_1_permille: u64,
}

impl Battle {
    pub(super) fn summarize(rows: &[TickRow], from: u64, totals: ChokeTotals) -> Option<Self> {
        (totals.sent_by_seat[1] > 0).then(|| {
            let tick_of = |index: usize| from + 1 + index as u64;
            let share = |seat: usize| {
                (totals.alive_by_seat[seat] * 1000)
                    .checked_div(totals.sent_by_seat[seat])
                    .unwrap_or(0)
            };
            Self {
                first_blow_tick: rows.iter().position(|row| row.hits > 0).map(tick_of),
                fought: rows.iter().map(|row| row.fighters_new).sum(),
                queued: totals.sent.saturating_sub(totals.fought),
                fight_ended_tick: rows
                    .iter()
                    .position(|row| row.alive_by_seat.contains(&0))
                    .map(tick_of),
                alive_seat_0_permille: share(0),
                alive_seat_1_permille: share(1),
            }
        })
    }
}

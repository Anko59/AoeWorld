//! Trees that fall due together take turns. A felling postpones its whole
//! forest to one deadline, so thousands can fall due on one tick.
use super::ResourceRecovery;

/// Seconds within which the trees of one deadline grow.
const TURNS: u64 = 10;

/// Trees grow by whole clumps: a small forest does it all on its deadline.
const CLUMP: usize = 32;

impl ResourceRecovery {
    /// The trees whose turn it is. Those of one deadline are shared out over
    /// the ticks that remain, rounded up to whole clumps, so the last of any
    /// number has grown within ten seconds.
    pub(super) fn taking_turns(&self, tick: u64, hz: u64) -> Vec<u64> {
        let turns = TURNS * hz.max(1);
        let due: Vec<(u64, u64)> = self.due.range(..=(tick, u64::MAX)).copied().collect();
        due.chunk_by(|a, b| a.0 == b.0)
            .flat_map(|together| {
                let left = turns.saturating_sub(tick - together[0].0).max(1);
                let share = (together.len() as u64).div_ceil(left) as usize;
                &together[..share.next_multiple_of(CLUMP).min(together.len())]
            })
            .map(|&(_, id)| id)
            .collect()
    }
}

#[cfg(test)]
mod tests;

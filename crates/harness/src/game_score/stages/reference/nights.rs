//! What each night's replay of the frozen late game cost. The nights are kept as comments on
//! the scale roadmap's issue; a night that costs much more than the ones before it fails its job.
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

const OPENS: &str = "<!-- late-game-night ";
const CLOSES: &str = " -->";
/// The nights a new one is compared with. A cost that was meant is the new normal after them.
const COMPARED: usize = 7;
/// The same list and code count the same to a few per mille: this many percent are the code's.
const DEARER: u64 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Night {
    pub(crate) run: u64,
    pub(crate) place: String,
    /// The frozen list that was played. Another list is another game.
    pub(crate) list: String,
    pub(crate) sha: String,
    pub(crate) units: u64,
    /// Instructions of all threads in one tick, as the game is played.
    pub(crate) per_tick: u64,
    /// Ticks from the first counted one to the last. Counts over another span do not compare.
    #[serde(default)]
    pub(crate) over: u64,
}

impl Night {
    /// The hidden line of a comment that [`Self::read`] finds again.
    pub(super) fn mark(&self) -> Result<String, serde_json::Error> {
        Ok(format!("{OPENS}{}{CLOSES}", serde_json::to_string(self)?))
    }

    pub(crate) fn read(body: &str) -> Option<Self> {
        let (_, rest) = body.split_once(OPENS)?;
        let (night, _) = rest.split_once(CLOSES)?;
        serde_json::from_str(night).ok()
    }

    /// In words, that this night costs a tenth more than the cheapest of the last ones.
    pub(super) fn dearer(&self, earlier: &[Self]) -> Option<String> {
        let mut same: Vec<&Self> = earlier
            .iter()
            .filter(|night| night.list == self.list && night.over == self.over)
            .filter(|night| night.run < self.run)
            .collect();
        same.sort_unstable_by_key(|night| Reverse(night.run));
        same.truncate(COMPARED);
        let best = same.into_iter().min_by_key(|night| night.per_tick)?;
        let more = self.per_tick.saturating_mul(100) / best.per_tick.max(1);
        (more >= 100 + DEARER).then(|| {
            format!(
                "The late game costs {} % more than on `{}` (nightly run {}): {} instead of {} instructions a tick on the same list. Look among the merges between the two commits.",
                more - 100,
                best.sha,
                best.run,
                self.per_tick,
                best.per_tick
            )
        })
    }
}

//! How one play of a fight ended. A prediction has the same form.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Seconds between two points of a curve of losses.
pub(super) const STEP: u64 = 10;

/// What one side lost.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Side {
    /// Units lost by arm: foot, archers, horse, siege, others, villagers.
    #[serde(default)]
    pub lost: BTreeMap<String, f64>,
    /// Finished buildings lost by kind, Farms aside.
    #[serde(default)]
    pub buildings_lost: BTreeMap<String, f64>,
    /// Units lost so far at second 10, 20 and so on; the last number holds to the end.
    #[serde(default)]
    pub curve: Vec<f64>,
    /// Living units in the middle half of the place at the end.
    #[serde(default)]
    pub holds: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Outcome {
    pub sides: [Side; 2],
    /// The second of the last loss of a unit or a building.
    pub seconds: f64,
    /// The side that has more than a quarter of its units left while the other has not: 0 or 1,
    /// and -1 when neither or both have.
    pub winner: i8,
}

/// The file of one play.
#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Play {
    pub outcome: Outcome,
    /// Processor time of the ticks, on the machine that recorded.
    pub cpu_ns: u64,
    pub unit_ticks: u64,
}

/// The winner of a fight with `left` of `men` units alive on each side.
pub(super) fn winner(left: [usize; 2], men: [usize; 2]) -> i8 {
    let beaten = |side: usize| left[side] * 4 <= men[side];
    match (beaten(0), beaten(1)) {
        (false, true) => 0,
        (true, false) => 1,
        _ => -1,
    }
}

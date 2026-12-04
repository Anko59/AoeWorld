use serde::{Deserialize, Serialize};

/// A count of observations and the nearest-rank 50th and 95th percentiles.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Quantiles {
    pub samples: u64,
    pub p50: Option<u64>,
    pub p95: Option<u64>,
}

impl Quantiles {
    pub fn of(mut values: Vec<u64>) -> Self {
        values.sort_unstable();
        let rank = |percent: usize| {
            (!values.is_empty()).then(|| values[(values.len() * percent).div_ceil(100) - 1])
        };
        Self {
            samples: values.len() as u64,
            p50: rank(50),
            p95: rank(95),
        }
    }
}

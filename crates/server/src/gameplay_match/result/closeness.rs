//! Closeness to victory per seat, in [0, 1]: the weighted mean of each feature's share among the
//! living seats (`features.rs`). A winner scores exactly 1 and an eliminated seat exactly 0,
//! whatever the features say. The weights are data (`closeness_weights.json`), read by name, so
//! a refit changes that file and nothing else.
use super::features::{FEATURES, Scale, Seat, Values};
use std::{collections::BTreeMap, sync::OnceLock};

const WEIGHTS: &str = include_str!("closeness_weights.json");

/// The weights in `FEATURES` order, checked once: every feature named exactly once, every weight
/// finite and not negative, and at least one above zero.
pub(crate) fn weights() -> Result<&'static [f64; FEATURES.len()], String> {
    static PARSED: OnceLock<Result<[f64; FEATURES.len()], String>> = OnceLock::new();
    PARSED
        .get_or_init(|| parse(WEIGHTS))
        .as_ref()
        .map_err(Clone::clone)
}

/// The weights named in `text`, in `FEATURES` order.
pub(crate) fn parse(text: &str) -> Result<[f64; FEATURES.len()], String> {
    let named: BTreeMap<String, f64> =
        serde_json::from_str(text).map_err(|error| format!("closeness weights: {error}"))?;
    if let Some(unknown) = named
        .keys()
        .find(|name| !FEATURES.iter().any(|(feature, _)| feature == name))
    {
        return Err(format!("closeness weights: unknown feature {unknown}"));
    }
    let mut ordered = [0.0; FEATURES.len()];
    for (slot, (name, _)) in ordered.iter_mut().zip(FEATURES) {
        let weight = *named
            .get(name)
            .ok_or_else(|| format!("closeness weights: no weight for {name}"))?;
        if !weight.is_finite() || weight < 0.0 {
            return Err(format!(
                "closeness weights: {name} must be a weight of 0 or more"
            ));
        }
        *slot = weight;
    }
    if ordered.iter().sum::<f64>() <= 0.0 {
        return Err("closeness weights: every weight is zero".to_owned());
    }
    Ok(ordered)
}

/// The outcome the score is computed for: the seats that have won, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub winners: Vec<aoe_core::PlayerId>,
}

/// Each seat's closeness, in the order of `seats`.
pub(crate) fn closeness(
    seats: &[Seat],
    weights: &[f64; FEATURES.len()],
    outcome: Outcome,
) -> Vec<f64> {
    let living = seats.iter().filter(|seat| seat.alive).count();
    // Each feature as a value in [0, 1] for every living seat, in `seats` order.
    let mut scores = vec![0.0; seats.len()];
    let mut sums = [0.0; FEATURES.len()];
    for seat in seats.iter().filter(|seat| seat.alive) {
        for (sum, value) in sums.iter_mut().zip(seat.features.values()) {
            *sum += value;
        }
    }
    for (index, seat) in seats.iter().enumerate() {
        if !seat.alive {
            continue;
        }
        let values: Values = seat.features.values();
        let mut weighted = 0.0;
        for (k, (_, scale)) in FEATURES.iter().enumerate() {
            let value = values[k];
            let sum = sums[k];
            let share = if sum > 0.0 {
                value / sum
            } else {
                1.0 / living.max(1) as f64
            };
            let number = match scale {
                Scale::Share => share,
                // Nothing lost by anyone: the penalty is absent, so every seat scores full.
                Scale::Penalty if sum <= 0.0 => 1.0,
                Scale::Penalty => 1.0 - share,
                Scale::Fraction => value.clamp(0.0, 1.0),
            };
            weighted += weights[k] * number;
        }
        let total: f64 = weights.iter().sum();
        scores[index] = (weighted / total).clamp(0.0, 1.0);
    }
    seats
        .iter()
        .zip(scores)
        .map(|(seat, score)| {
            if outcome.winners.contains(&seat.player) {
                1.0
            } else if !seat.alive {
                0.0
            } else {
                score
            }
        })
        .collect()
}

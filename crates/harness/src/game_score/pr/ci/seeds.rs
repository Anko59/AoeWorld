//! More seeds for a stage that came out red. A key row that moved beyond its usual spread at one
//! seed may be the seed: on one code, the share of orders arrived in the late stage went from 41.6%
//! to 47.4% over four seeds. So both sides are played again at four other seeds, and the middle
//! value of the five of one side is compared with the middle value of the other's. The tolerance
//! stays the one of a single seed, and no floor or limit moves; but the longest wait or stand still
//! of one unit (`spread::ONE_UNIT`), when the merge base's own five games spread further
//! than the night's did, is judged by that wider range. A stage with no red effect is not played
//! again, and what is stored for other pull requests stays the numbers of the first seed.
use super::super::{BoxError, Run, Runner, WAIT, base, numbers, spread::Spread, verdict::Verdicts};
use serde_json::Value;

/// The seeds played beside the first run's seed 1: five in all, so one value is the middle.
pub(in crate::game_score::pr) const SEEDS: [u64; 4] = [2, 3, 4, 5];
/// What the verdict lines say the numbers were compared at.
pub(in crate::game_score::pr) const PLAYED: &str = "the middle of five seeds";

/// The reports of the seeds, in their order.
pub(in crate::game_score) struct Played {
    pub branch: Vec<Value>,
    pub base: Vec<Value>,
}

/// The key rows of `verdicts` that a seed can move: not the counted cost, which the other seeds do
/// not count.
fn red(verdicts: &Verdicts) -> Vec<String> {
    verdicts
        .regressions
        .iter()
        .filter(|row| {
            numbers::by_declaration(&row.number)
                .or_else(|| numbers::find(&row.number))
                .is_some_and(|known| known.kind == numbers::Kind::Effect)
        })
        .map(|row| {
            let window = row.window.as_deref().unwrap_or_default();
            format!("{window} {} {:+.1}%", row.number, row.percent)
        })
        .collect()
}

/// Whether the other seeds are worth playing: a stage, two runs that agree, and a red effect.
pub(in crate::game_score::pr) fn wanted(run: &Run, verdicts: &Verdicts) -> bool {
    run.stage.is_some() && verdicts.determinism_holds && !red(verdicts).is_empty()
}

/// The line that says why the stage was played again, with what the first seed showed.
pub(in crate::game_score::pr) fn note(first: &Verdicts) -> String {
    format!(
        "played again at seeds 2 to 5 on both sides, because at seed 1 these moved beyond their \
         spread: {}; every judged effect below is the middle value of the five seeds",
        red(first).join(", ")
    )
}

/// The merge base and the branch with the middle value of the five seeds in place of every effect,
/// and `spread` as those games of the merge base widen it for the numbers one unit decides.
pub(in crate::game_score::pr) fn replay(
    run: &Run,
    runner: &dyn Runner,
    (base, branch): (&Value, &Value),
    spread: &Spread,
) -> Result<(Value, Value, Spread), BoxError> {
    // The scratch worktree is shared, as for the first play of the merge base.
    let _held = base::lock(&run.home, WAIT)?;
    let mut played = runner.play_seeds(run, &SEEDS)?;
    let middles = (
        settled(base, &played.base)?,
        settled(branch, &played.branch)?,
    );
    played.base.push(base.clone());
    Ok((middles.0, middles.1, spread.or_wider(&played.base)?))
}

fn named<'a>(list: &'a Value, id: &Value) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item["id"] == *id)
}

/// `first` with, for every number of every window's `service`, its middle value over `first` and
/// `others`. A seed that lacks a window is an error: a middle of fewer seeds is another measure.
fn settled(first: &Value, others: &[Value]) -> Result<Value, BoxError> {
    if others.len() != SEEDS.len() {
        return Err(format!("{} seeds of {} came back", others.len(), SEEDS.len()).into());
    }
    let mut settled = first.clone();
    for scenario in settled["scenarios"].as_array_mut().into_iter().flatten() {
        let id = scenario["id"].clone();
        for window in scenario["windows"].as_array_mut().into_iter().flatten() {
            let mut all = vec![window["service"].clone()];
            for other in others {
                let same = named(&other["scenarios"], &id)
                    .and_then(|scenario| named(&scenario["windows"], &window["id"]))
                    .ok_or_else(|| format!("a seed has no window {} of {id}", window["id"]))?;
                all.push(same["service"].clone());
            }
            window["service"] = middle(&all.iter().collect::<Vec<_>>());
        }
    }
    Ok(settled)
}

/// The middle value, number by number. What is no number at every seed stays the first seed's.
fn middle(all: &[&Value]) -> Value {
    if let Value::Object(first) = all[0] {
        return first
            .iter()
            .map(|(key, value)| {
                let each: Option<Vec<&Value>> = all.iter().map(|one| one.get(key)).collect();
                (
                    key.clone(),
                    each.map_or_else(|| value.clone(), |each| middle(&each)),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    let mut values: Vec<(f64, &Value)> = all
        .iter()
        .filter_map(|value| Some((value.as_f64()?, *value)))
        .collect();
    if values.len() < all.len() {
        return all[0].clone();
    }
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    values[values.len() / 2].1.clone()
}

#[cfg(test)]
#[path = "tests/seeds.rs"]
mod tests;

//! How far a predicted end is from the watched plays, beside how far one watched play is from the
//! others: that is chance.
use super::outcome::{Outcome, Side};
use std::collections::BTreeMap;

/// What is compared, in the order of the errors.
pub(super) const METRICS: [(&str, &str); 6] = [
    ("losses by side and arm", "% of the side"),
    ("losses over time", "% of the side"),
    ("who holds the ground", "% of the side"),
    ("buildings lost", "% of the buildings"),
    ("duration", "seconds"),
    ("winner", "% of plays"),
];

/// The units and buildings of both sides at the start.
#[derive(Clone, Copy, Debug)]
pub(super) struct Strength {
    pub men: [usize; 2],
    pub buildings: usize,
}

type Errors = [Option<f64>; METRICS.len()];

fn mean(values: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = values.len().max(1) as f64;
    values.sum::<f64>() / count
}

/// The distance of two counts by name.
fn apart(a: &BTreeMap<String, f64>, b: &BTreeMap<String, f64>) -> f64 {
    let only_b = b.iter().filter(|(name, _)| !a.contains_key(*name));
    let of_a = a
        .iter()
        .map(|(name, n)| (n - b.get(name).unwrap_or(&0.0)).abs());
    of_a.sum::<f64>() + only_b.map(|(_, n)| n.abs()).sum::<f64>()
}

fn average(of: &[&BTreeMap<String, f64>]) -> BTreeMap<String, f64> {
    let mut sum = BTreeMap::new();
    for counts in of {
        for (name, n) in counts.iter() {
            *sum.entry(name.clone()).or_default() += n / of.len() as f64;
        }
    }
    sum
}

/// A curve at its point `n`: the last number holds after the end.
fn at(curve: &[f64], n: usize) -> f64 {
    curve.get(n).or(curve.last()).copied().unwrap_or(0.0)
}

/// The errors of `guess` against the mean of `truth`.
pub(super) fn errors(guess: &Outcome, truth: &[&Outcome], start: Strength) -> Errors {
    let (mut losses, mut time, mut ground, mut razed) = (0.0, 0.0, 0.0, 0.0);
    for side in 0..2 {
        let men = start.men[side].max(1) as f64;
        let sides: Vec<&Side> = truth.iter().map(|o| &o.sides[side]).collect();
        let mine = &guess.sides[side];
        let lost: Vec<_> = sides.iter().map(|s| &s.lost).collect();
        losses += apart(&mine.lost, &average(&lost)) / men * 50.0;
        let long = sides.iter().map(|s| s.curve.len()).max().unwrap_or(0);
        let long = long.max(mine.curve.len());
        let gaps: Vec<f64> = (0..long)
            .map(|n| {
                let real = mean(sides.iter().map(|s| at(&s.curve, n)));
                (at(&mine.curve, n) - real).abs()
            })
            .collect();
        time += mean(gaps.into_iter()) / men * 50.0;
        let held = mean(sides.iter().map(|s| s.holds));
        ground += (mine.holds - held).abs() / men * 50.0;
        let fallen: Vec<_> = sides.iter().map(|s| &s.buildings_lost).collect();
        razed += apart(&mine.buildings_lost, &average(&fallen));
    }
    let razed = (start.buildings > 0).then(|| razed / start.buildings as f64 * 100.0);
    let seconds = (guess.seconds - mean(truth.iter().map(|o| o.seconds))).abs();
    let other = truth.iter().filter(|o| o.winner != guess.winner).count();
    let winner = other as f64 / truth.len().max(1) as f64 * 100.0;
    [
        Some(losses),
        Some(time),
        Some(ground),
        razed,
        Some(seconds),
        Some(winner),
    ]
}

/// The errors of each play of `truth` against the others, on average.
pub(super) fn chance(truth: &[&Outcome], start: Strength) -> Errors {
    let all: Vec<Errors> = (0..truth.len())
        .map(|n| {
            let mut others = truth.to_vec();
            let one = others.remove(n);
            errors(one, &others, start)
        })
        .collect();
    averaged(&all)
}

pub(super) fn averaged(all: &[Errors]) -> Errors {
    std::array::from_fn(|metric| {
        let found: Vec<f64> = all.iter().filter_map(|e| e[metric]).collect();
        (!found.is_empty()).then(|| mean(found.into_iter()))
    })
}

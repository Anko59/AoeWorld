use super::{
    BoxError, CANDIDATES, KINDS, Mind, pairs,
    trial::{Grade, ResultRow},
};
use std::fmt::Write;

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0., 0u32), |(sum, n), x| (sum + x, n + 1));
    sum / f64::from(n.max(1))
}

fn timing(grades: &[Grade], time: impl Fn(&Grade) -> Option<u64>, hz: f64) -> String {
    let times: Vec<_> = grades.iter().filter_map(time).collect();
    if times.is_empty() {
        return "— (0)".into();
    }
    format!(
        "{:.2} ({})",
        mean(times.iter().map(|&t| t as f64 / hz)),
        times.len()
    )
}

fn line(table: &mut String, pair: [Mind; 2], grades: &[Grade], hz: f64) -> Result<(), BoxError> {
    let goals = grades.iter().filter(|g| g.goal).count();
    let average = |get: fn(&Grade) -> f64| mean(grades.iter().map(get));
    writeln!(
        table,
        "| {:?} v {:?} | {}/{} | {:.1} | {:.1} | {:.1} | {} | {:.1}% | {} | {:.1}% | {:.1} |",
        pair[0],
        pair[1],
        goals,
        grades.len(),
        average(|g| g.destroyed),
        average(|g| g.lost),
        average(|g| f64::from(g.spent)),
        timing(grades, |g| g.held_since, hz),
        100. * average(|g| g.arrival),
        timing(grades, |g| g.t90, hz),
        100. * average(|g| f64::from(g.officer)),
        average(|g| g.survivors as f64)
    )?;
    Ok(())
}

// The independent observation is the field. Never count its swaps or its chance draws as new fields.
pub(super) fn sign_p(wins: usize, losses: usize) -> f64 {
    let n = wins + losses;
    let mut term = 0.5_f64.powi(n as i32);
    let mut tail = term;
    for i in 1..=wins.min(losses) {
        term *= (n + 1 - i) as f64 / i as f64;
        tail += term;
    }
    (2. * tail).min(1.)
}

pub(super) fn grades(rows: &[ResultRow], table: &mut String) -> Result<(), BoxError> {
    let hz = rows[0].hz as f64;
    let mut worst = f64::INFINITY;
    let mut worst_kind = KINDS[0];
    let pairs = pairs(CANDIDATES.len());
    let contrasts = KINDS.len() * pairs.iter().filter(|p| p[0] != p[1]).count();
    for kind in KINDS {
        writeln!(
            table,
            "## {kind:?}\n\n| Mind v opponent | Goal | Destroyed | Lost | Spent | Held from s (n) | Arrival | t90 s (n) | Leader alive | Men alive |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
        )?;
        let mut notes = String::new();
        for &pair in &pairs {
            let games: Vec<_> = rows
                .iter()
                .filter(|r| r.job.kind == kind && oriented(r.job.minds, r.job.swapped) == pair)
                .collect();
            let sides = games
                .iter()
                .map(|r| oriented(r.grades, r.job.swapped))
                .collect::<Vec<_>>();
            let a = sides.iter().map(|s| s[0]).collect::<Vec<_>>();
            let b = sides.iter().map(|s| s[1]).collect::<Vec<_>>();
            line(table, pair, &a, hz)?;
            if pair[0] == pair[1] {
                if sides
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .any(|s| s[0] != [s[1][1], s[1][0]])
                {
                    return Err("self replay changed under label swap".into());
                }
                let field_scores: Vec<_> = sides
                    .as_chunks::<6>()
                    .0
                    .iter()
                    .map(|field| mean(field.iter().map(|g| f64::from(g[0].goal))))
                    .collect();
                let low = field_scores.iter().copied().fold(1_f64, f64::min);
                let high = field_scores.iter().copied().fold(0_f64, f64::max);
                let seat =
                    |i: usize| 100. * mean(sides.iter().step_by(2).map(|g| f64::from(g[i].goal)));
                writeln!(
                    notes,
                    "Self goals by physical seat {:.1}% left and {:.1}% right. Paired field rates range from {:.1}% to {:.1}%.",
                    seat(0),
                    seat(1),
                    100. * low,
                    100. * high
                )?;
                let bias = mean(sides.iter().map(|s| f64::from(s[0].goal != s[1].goal)));
                let noise = mean(sides.as_chunks::<6>().0.iter().map(|s| {
                    let net = |i: usize| s[i][0].destroyed - s[i][0].lost;
                    (net(0) - net(2))
                        .abs()
                        .max((net(0) - net(4)).abs())
                        .max((net(2) - net(4)).abs())
                }));
                writeln!(
                    notes,
                    "Self play, {:.1}% of legs have different goal outcomes between sides. Mean range of first-seat net damage across draws is {noise:.1} resources.",
                    bias * 100.
                )?;
                continue;
            }
            line(table, [pair[1], pair[0]], &b, hz)?;
            let deltas: Vec<_> = sides
                .as_chunks::<6>()
                .0
                .iter()
                .map(|s| {
                    s.iter()
                        .map(|g| i32::from(g[0].goal) - i32::from(g[1].goal))
                        .sum::<i32>()
                })
                .collect();
            let wins = deltas.iter().filter(|&&d| d > 0).count();
            let losses = deltas.iter().filter(|&&d| d < 0).count();
            let pp = 100. * mean(deltas.iter().map(|&d| f64::from(d) / 6.));
            if pair == [Mind::Today, Mind::Nearest] && -pp < worst {
                worst = -pp;
                worst_kind = kind;
            }
            writeln!(
                notes,
                "{:?} − {:?} goal {pp:+.1} pp, fields {wins} won, {losses} lost, {} tied, two-sided p={:.5}.",
                pair[0],
                pair[1],
                deltas.len() - wins - losses,
                sign_p(wins, losses)
            )?;
        }
        writeln!(table, "\n{notes}")?;
    }
    writeln!(
        table,
        "Worst kind for Nearest versus Today is {worst_kind:?} at {worst:+.1} goal pp. Exploratory only. At 5% across {contrasts} contrasts require p ≤ 0.05/{contrasts} on independent fields.\n"
    )?;
    Ok(())
}

pub(super) fn oriented<T: Copy>(pair: [T; 2], swap: bool) -> [T; 2] {
    if swap { [pair[1], pair[0]] } else { pair }
}

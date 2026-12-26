//! One scale for all places. The nightly game moves to another place almost
//! every day, and a larger place costs more, so a line of what was measured
//! jumps with every move. Here each place gets one factor: a value is
//! (how far the game has come) x (what this place is like). Two things tell
//! the places apart from the progress:
//!
//! - a place that is played again is measured against its own first games;
//! - two places played within [`TOGETHER`] of each other were played by almost
//!   the same game, so their levels at that moment are taken as equal.
//!
//! No choice of factors fits all of it at once; the one with the smallest sum
//! of squared leaps (in logarithms) is taken. Places that no such pair links
//! stay apart: they are other groups, and a line breaks between them.
//! It is a rough guide: what changed between the last game on one place and the
//! first on the next is spread over the leaps, not measured.
use std::collections::BTreeMap;

/// Two visits this close (seconds) link their places: 36 hours.
const TOGETHER: i64 = 36 * 3600;
/// The games at the end of one visit and the start of the next that are compared.
const EDGE: usize = 3;
/// Counts that are never larger than this say nothing in percent.
const SMALL: f64 = 20.0;

/// Fewer games than this on a new place say nothing about a change.
pub(crate) const FEW: usize = 4;

/// One measurement: when (seconds), on which place (its number), what.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    pub(crate) at: i64,
    pub(crate) place: usize,
    pub(crate) value: f64,
}

/// What brings a place to the scale of the latest place of its group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Factor {
    pub(crate) by: f64,
    /// Places with the same number are linked; the latest place is in group 0.
    pub(crate) group: usize,
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => 0.0,
        _ if n % 2 == 1 => values[n / 2],
        _ => (values[n / 2 - 1] + values[n / 2]) / 2.0,
    }
}

/// Solves `a x = b` for a small matrix that has a solution.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for c in 0..n {
        let pivot = (c..n)
            .max_by(|x, y| a[*x][c].abs().total_cmp(&a[*y][c].abs()))
            .unwrap_or(c);
        a.swap(c, pivot);
        b.swap(c, pivot);
        let row = a[c].clone();
        for r in (0..n).filter(|r| *r != c) {
            let f = a[r][c] / row[c];
            for (cell, above) in a[r].iter_mut().zip(&row) {
                *cell -= f * above;
            }
            b[r] -= f * b[c];
        }
    }
    (0..n).map(|i| b[i] / a[i][i]).collect()
}

/// Whether percents of these numbers mean something: no zero among them, and more
/// than a handful when they are counts.
fn telling(points: &[Point]) -> bool {
    let whole = points.iter().all(|p| p.value.fract() == 0.0);
    let most = points.iter().map(|p| p.value).fold(0.0, f64::max);
    !points.is_empty() && points.iter().all(|p| p.value > 0.0) && (!whole || most >= SMALL)
}

/// The factor of each place of `points` (in time order). `None` when the
/// numbers have no common scale: a zero among them, or only small counts.
pub(crate) fn factors(points: &[Point]) -> Option<BTreeMap<usize, Factor>> {
    if !telling(points) {
        return None;
    }
    let mut visits: Vec<&[Point]> = points.chunk_by(|a, b| a.place == b.place).collect();
    visits.retain(|v| !v.is_empty());
    let mut places: Vec<usize> = points.iter().map(|p| p.place).collect();
    places.sort_unstable();
    places.dedup();
    let index = |place: usize| places.binary_search(&place).unwrap_or(0);
    let level = |games: &[Point]| median(games.iter().map(|p| p.value.ln()).collect());
    // Each move between two places: from, to, and the leap in logarithms.
    let moves: Vec<(usize, usize, f64)> = visits
        .windows(2)
        .filter_map(|pair| {
            let (old, new) = (pair[0], pair[1]);
            let gap = new.first()?.at - old.last()?.at;
            let leap =
                level(&new[..EDGE.min(new.len())]) - level(&old[old.len().saturating_sub(EDGE)..]);
            (gap <= TOGETHER).then(|| (index(old[0].place), index(new[0].place), leap))
        })
        .collect();
    // Groups of linked places: each takes the smallest number it can reach.
    let mut group: Vec<usize> = (0..places.len()).collect();
    for _ in 0..places.len() {
        for &(a, b, _) in &moves {
            let low = group[a].min(group[b]);
            (group[a], group[b]) = (low, low);
        }
    }
    // The latest place of each group is its measure, newest group first.
    let mut latest: Vec<usize> = Vec::new();
    for visit in visits.iter().rev() {
        let place = index(visit[0].place);
        if !latest.iter().any(|l| group[*l] == group[place]) {
            latest.push(place);
        }
    }
    let n = places.len();
    let (mut a, mut b) = (vec![vec![0.0; n]; n], vec![0.0; n]);
    for &(from, to, leap) in &moves {
        a[from][from] += 1.0;
        a[to][to] += 1.0;
        a[from][to] -= 1.0;
        a[to][from] -= 1.0;
        b[to] += leap;
        b[from] -= leap;
    }
    for &place in &latest {
        a[place] = vec![0.0; n];
        a[place][place] = 1.0;
        b[place] = 0.0;
    }
    let level = solve(a, b);
    Some(
        places
            .iter()
            .enumerate()
            .map(|(i, place)| {
                let number = latest.iter().position(|l| group[*l] == group[i]);
                let factor = Factor {
                    by: (-level[i]).exp(),
                    group: number.unwrap_or(0),
                };
                (*place, factor)
            })
            .collect(),
    )
}

/// How a number moved inside the visits of `points`, which are in time order and
/// carry their visit as the place: the middle of the last games of each visit
/// against the middle of its first ones, over all visits. A visit of under [`FEW`]
/// games, with a zero or with small counts only, is left out. What happened from one
/// visit to the next is left out, since those games do not compare.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Moved {
    /// The first level.
    pub(crate) first: f64,
    /// The changes multiplied: 1.1 is 10% more.
    pub(crate) by: f64,
    /// The changes added up.
    pub(crate) sum: f64,
}

pub(crate) fn moved(points: &[Point]) -> Option<Moved> {
    let mut found: Option<Moved> = None;
    for visit in points.chunk_by(|a, b| a.place == b.place) {
        let edge = EDGE.min(visit.len() / 2);
        let middle = |games: &[Point]| median(games.iter().map(|p| p.value).collect());
        let (first, last) = (middle(&visit[..edge]), middle(&visit[visit.len() - edge..]));
        if visit.len() < FEW || !telling(visit) {
            continue;
        }
        let all = found.get_or_insert(Moved {
            first,
            by: 1.0,
            sum: 0.0,
        });
        all.by *= last / first;
        all.sum += last - first;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Point, factors, median, moved};

    const HOUR: i64 = 3600;
    const DAY: i64 = 24 * HOUR;

    /// `days` in order: the place of each day and that day's progress; four games
    /// a day. What is measured is progress x the size of the place.
    fn played(days: &[(i64, usize, f64)], size: &[f64]) -> Vec<Point> {
        let game = |(day, place, progress): &(i64, usize, f64)| {
            let (day, place, progress) = (*day, *place, *progress);
            (0..4).map(move |n| (day * DAY + n * 5 * HOUR, place, progress))
        };
        days.iter()
            .flat_map(game)
            .map(|(at, place, progress)| Point {
                at,
                place,
                value: progress * size[place],
            })
            .collect()
    }

    /// The last game against the first, on one scale.
    fn whole(points: &[Point]) -> f64 {
        let factors = factors(points).unwrap();
        let scaled = |p: &Point| p.value * factors[&p.place].by;
        scaled(points.last().unwrap()) / scaled(&points[0])
    }

    fn near(a: f64, b: f64) -> bool {
        (a / b - 1.0).abs() < 0.02
    }

    #[test]
    fn a_change_hidden_under_moves_between_places_is_found() {
        // Three places of very different size, each played twice; the game
        // halves its cost in the middle of the third day's place.
        let size = [1000.0, 7000.0, 300.0];
        let mut points = played(
            &[
                (0, 0, 1.0),
                (1, 1, 1.0),
                (2, 2, 1.0),
                (3, 0, 0.5),
                (4, 1, 0.5),
                (5, 2, 0.5),
            ],
            &size,
        );
        // The change lands between two games of one place, not at a move.
        for p in points
            .iter_mut()
            .filter(|p| p.at >= 2 * DAY + 10 * HOUR && p.at < 3 * DAY)
        {
            p.value *= 0.5;
        }
        let factors = factors(&points).unwrap();
        for p in &points {
            let progress = if p.at < 2 * DAY + 10 * HOUR { 1.0 } else { 0.5 };
            let scaled = p.value * factors[&p.place].by;
            assert!(near(scaled, 300.0 * progress), "{scaled} at {}", p.at);
        }
    }

    #[test]
    fn a_change_that_lands_at_a_move_is_held_by_the_places_played_again() {
        // Between day 1 and 2 the cost halves, exactly when the place changes.
        // Alone, that leap looks like a cheaper place; the second visits know better.
        let size = [1000.0, 7000.0, 300.0];
        let points = played(
            &[
                (0, 0, 1.0),
                (1, 1, 1.0),
                (2, 2, 0.5),
                (3, 0, 0.5),
                (4, 1, 0.5),
                (5, 2, 0.5),
            ],
            &size,
        );
        let all = whole(&points);
        assert!((0.4..0.7).contains(&all), "{all}");
        assert!(near(whole(&points[..12]), 1.0));
    }

    #[test]
    fn places_far_apart_in_time_are_not_linked() {
        let points = played(
            &[(0, 0, 1.0), (1, 1, 1.0), (9, 2, 1.0), (10, 3, 1.0)],
            &[10.0, 20.5, 40.0, 80.0],
        );
        let factors = factors(&points).unwrap();
        assert_eq!([0, 1, 2, 3].map(|p| factors[&p].group), [1, 1, 0, 0]);
        // Each group is on the scale of its own latest place.
        assert!(near(factors[&3].by, 1.0) && near(factors[&2].by, 2.0));
        assert!(near(factors[&1].by, 1.0) && near(factors[&0].by, 2.05));
    }

    #[test]
    fn the_latest_place_keeps_its_own_numbers() {
        let points = played(&[(0, 0, 1.0), (1, 1, 1.0)], &[1000.0, 50.0]);
        assert_eq!(factors(&points).unwrap()[&1].by, 1.0);
    }

    #[test]
    fn a_zero_or_a_handful_has_no_common_scale() {
        let zero = played(&[(0, 0, 1.0), (1, 1, 0.0)], &[1000.0, 50.0]);
        assert!(factors(&zero).is_none());
        let few = played(&[(0, 0, 1.0), (1, 1, 1.0)], &[3.0, 12.0]);
        assert!(factors(&few).is_none());
        assert!(factors(&[]).is_none());
    }

    #[test]
    fn a_number_moves_only_inside_a_visit() {
        // 10% more on the first place, five times as much on the next, where it halves.
        let point = |(at, (place, value)): (usize, (usize, f64))| Point {
            at: at as i64 * HOUR,
            place,
            value,
        };
        let line = |games: &[(usize, f64)]| -> Vec<Point> {
            games.iter().copied().enumerate().map(point).collect()
        };
        let visit = |place, first, last| [first, first, last, last].map(|value| (place, value));
        let mut games = visit(0, 100.0, 110.0).to_vec();
        games.extend(visit(1, 500.0, 250.0));
        games.extend([(2, 9000.0), (2, 90.0), (2, 90.0)]);
        let points = line(&games);
        let found = moved(&points).unwrap();
        assert!(near(found.by, 0.55), "{found:?}");
        assert!(near(found.first, 100.0) && near(found.sum, -240.0));
        // Three games on a new place say nothing about a change.
        assert_eq!(moved(&points[8..]), None);
        // Neither does a handful, nor a count that ends at zero; the next visit still counts.
        assert_eq!(moved(&line(&visit(0, 1.0, 2.0))), None);
        let mut ended = visit(0, 30.0, 0.0).to_vec();
        ended.extend(visit(1, 100.0, 300.0));
        assert!(near(moved(&line(&ended)).unwrap().by, 3.0));
        assert_eq!(median(vec![3.0, 1.0]), 2.0);
    }
}

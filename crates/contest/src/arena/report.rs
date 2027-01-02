//! The result file the page reads (`contest.json`) and the same as a table.
use super::{
    BoxError, League, Player, Who,
    scene::Scene,
    trial::{Grade, Row},
};
use aoe_server::civilisations::Civilisations;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

/// Raise it when a field changes its name or meaning.
const VERSION: u32 = 1;

#[derive(Serialize)]
pub(super) struct Contest {
    version: u32,
    pub stage: String,
    /// False when every realm plays the general civilisation.
    civilisations: bool,
    legs: usize,
    pub seconds: f64,
    /// Names the game whose land was played.
    pub night: String,
    /// Results add up while these are the same: today's Captain, the scenes and the points.
    rules: String,
    minds: Vec<Mind>,
    kinds: Vec<Kind>,
    /// Today's mind against itself: how each type of Captain does.
    types: Vec<Type>,
}

#[derive(Serialize)]
struct Mind {
    name: &'static str,
    idea: &'static str,
    source: &'static str,
    /// Games it lost because its code panicked or it was stopped.
    crashes: usize,
    /// The kind of scene from which on it lost every game, because an answer never ended or
    /// filled the memory.
    stopped: Option<String>,
}

#[derive(Serialize)]
struct Kind {
    kind: String,
    group: String,
    title: String,
    /// Two minds meet; else each mind plays the same scene alone.
    duel: bool,
    results: Vec<Result>,
}

#[derive(Debug, Serialize)]
pub(super) struct Result {
    mind: &'static str,
    legs: usize,
    /// Pieces of land.
    land: usize,
    /// Points out of 100, and today's mind in the same legs.
    pub points: f64,
    pub today: f64,
    goal: f64,
    destroyed: f64,
    lost: f64,
    spent: f64,
    /// Mean second from which the goal was held, where it was reached.
    held: Option<f64>,
    /// Fields on which the mind did better or worse than today's.
    pub better: usize,
    pub worse: usize,
    /// Two-sided sign test over those fields.
    chance: f64,
}

#[derive(Serialize)]
struct Type {
    name: String,
    legs: usize,
    goal: f64,
    points: f64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Cost {
    pub kind: String,
    pub mind: String,
    /// Instructions per living soldier and tick, both sides together.
    pub game: f64,
    /// Of these, what the minds spent on their answers.
    pub captains: f64,
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0., 0_u32), |(sum, n), x| (sum + x, n + 1));
    sum / f64::from(n.max(1))
}

/// A field is one observation, however often chance was drawn on it.
pub(super) fn chance(wins: usize, losses: usize) -> f64 {
    let n = wins + losses;
    // The likeliest count of the tail in logarithms, since 0.5 to the power n leaves the range
    // of numbers, and the others as shares of it.
    let (mut most, mut share, mut shares) = (n as f64 * 0.5_f64.ln(), 1., 1.);
    for i in (1..=wins.min(losses)).rev() {
        let step = i as f64 / (n + 1 - i) as f64;
        most -= step.ln();
        share *= step;
        shares += share;
    }
    (2. * most.exp() * shares).min(1.)
}

impl Contest {
    pub fn stop(&mut self, stopped: &[(Who, String)]) {
        for (who, kind) in stopped {
            let it = self.minds.iter_mut().find(|mind| mind.name == who.name());
            if let Some(mind) = it {
                mind.stopped = Some(kind.clone());
            }
        }
    }
}

fn crashes(rows: &[Row], mind: Who) -> usize {
    let broke = |row: &&Row| {
        let mut sides = row.job.minds.iter().zip(row.crashed);
        sides.any(|(&who, crashed)| crashed && who == Player::Mind(mind))
    };
    rows.iter().filter(broke).count()
}

/// `mind` and today's mind in the same circumstances, by field.
fn compared(rows: &[&Row], duel: bool, mind: Who) -> Vec<(usize, Grade, Grade)> {
    let today = Player::Mind(Who::Today);
    let it = Player::Mind(mind);
    if duel {
        let meets = |r: &&&Row| r.job.minds == [it, today] || r.job.minds == [today, it];
        return rows
            .iter()
            .filter(meets)
            .flat_map(|r| {
                let own = usize::from(r.job.minds[0] != it);
                let pair = (r.job.field, r.grades[own], r.grades[1 - own]);
                // The same mind on both sides counts once for each.
                let back = (mind == Who::Today).then_some((r.job.field, r.grades[1], r.grades[0]));
                [Some(pair), back].into_iter().flatten()
            })
            .collect();
    }
    let of = |who: Player| rows.iter().filter(move |r| r.job.minds[0] == who);
    of(it)
        .zip(of(today))
        .map(|(a, b)| (a.job.field, a.grades[0], b.grades[0]))
        .collect()
}

pub(super) fn result(rows: &[&Row], duel: bool, mind: Who) -> Result {
    let legs = compared(rows, duel, mind);
    let mut fields: BTreeMap<usize, f64> = BTreeMap::new();
    for (field, own, today) in &legs {
        *fields.entry(*field).or_default() += own.points - today.points;
    }
    let better = fields.values().filter(|&&d| d > 1e-6).count();
    let worse = fields.values().filter(|&&d| d < -1e-6).count();
    let of = |get: fn(&Grade) -> f64| mean(legs.iter().map(|(_, own, _)| get(own)));
    let hz = f64::from(aoe_server::Config::DEFAULT_SIM_HZ);
    let held: Vec<_> = legs.iter().filter_map(|(_, own, _)| own.held).collect();
    Result {
        mind: mind.name(),
        legs: legs.len(),
        land: fields.len(),
        points: of(|g| g.points),
        today: mean(legs.iter().map(|(_, _, today)| today.points)),
        goal: of(|g| f64::from(u8::from(g.goal))),
        destroyed: of(|g| g.destroyed),
        lost: of(|g| g.lost),
        spent: of(|g| g.spent),
        held: (!held.is_empty()).then(|| mean(held.iter().map(|&t| t as f64 / hz))),
        better,
        worse,
        chance: chance(better, worse),
    }
}

pub(super) fn contest(
    scenes: &[Scene],
    rows: &[Row],
    minds: &[Who],
    civilisations: Option<&Civilisations>,
) -> Contest {
    let league = scenes.first().map_or_else(Default::default, |s| s.league);
    let mut kinds = Vec::new();
    for (i, scene) in scenes.iter().enumerate() {
        let played: Vec<_> = rows.iter().filter(|r| r.job.scene == i).collect();
        if !played.is_empty() {
            kinds.push(Kind {
                kind: scene.kind.clone(),
                group: scene.group.clone(),
                title: scene.title.clone(),
                duel: scene.duel(),
                results: minds
                    .iter()
                    .map(|&m| result(&played, scene.duel(), m))
                    .collect(),
            });
        }
    }
    let names: BTreeMap<u16, &str> =
        civilisations.map_or_else(BTreeMap::new, |c| c.names().collect());
    let mut types: BTreeMap<String, Vec<Grade>> = BTreeMap::new();
    let today = Player::Mind(Who::Today);
    for row in rows.iter().filter(|r| r.job.minds == [today; 2]) {
        for (grade, id) in row.grades.iter().zip(row.leaders) {
            if let Some((kind, _)) = id.and_then(|id| aoe_core::captain(names.get(&id)?)) {
                types.entry(format!("{kind:?}")).or_default().push(*grade);
            }
        }
    }
    Contest {
        version: VERSION,
        stage: String::new(),
        civilisations: civilisations.is_some(),
        legs: rows.len(),
        seconds: 0.,
        night: String::new(),
        rules: match scenes.first().map(|s| s.captain) {
            // Generals are compared under one Captain.
            Some(captain) if captain != Who::Today => {
                let [_, source] = captain.about(League::Captains);
                format!("{} {} {source}", league.rules(), captain.name())
            }
            _ => league.rules().into(),
        },
        minds: minds
            .iter()
            .map(|m| {
                let [idea, source] = m.about(league);
                Mind {
                    name: m.name(),
                    idea,
                    source,
                    crashes: crashes(rows, *m),
                    stopped: None,
                }
            })
            .collect(),
        kinds,
        types: types
            .into_iter()
            .map(|(name, legs)| Type {
                name,
                legs: legs.len(),
                goal: mean(legs.iter().map(|g| f64::from(u8::from(g.goal)))),
                points: mean(legs.iter().map(|g| g.points)),
            })
            .collect(),
    }
}

pub(super) fn write(out: &Path, contest: &Contest) -> std::result::Result<(), BoxError> {
    fs::write(
        out.join("contest.json"),
        serde_json::to_vec_pretty(contest)?,
    )?;
    let mut table = format!(
        "# {}\n\n{} fights in {:.0} s. Civilisations: {}.\n\n| Scene | Mind | Points | Today | Goal | Destroyed | Lost | Spent | Held from s | Fields better / worse |\n|---|---|---:|---:|---:|---:|---:|---:|---:|---:|\n",
        contest.stage,
        contest.legs,
        contest.seconds,
        if contest.civilisations {
            "their own"
        } else {
            "NONE, every realm plays the general one"
        },
    );
    for kind in &contest.kinds {
        for r in &kind.results {
            let held = r.held.map_or_else(|| "-".into(), |s| format!("{s:.0}"));
            writeln!(
                table,
                "| {} | {} | {:.1} | {:.1} | {:.0}% | {:.0}% | {:.0}% | {:.0}% | {held} | {} / {} |",
                kind.title,
                r.mind,
                r.points,
                r.today,
                100. * r.goal,
                100. * r.destroyed,
                100. * r.lost,
                100. * r.spent,
                r.better,
                r.worse
            )?;
        }
    }
    if !contest.types.is_empty() {
        table.push_str("\n| Captain | Sides | Goal | Points |\n|---|---:|---:|---:|\n");
        for t in &contest.types {
            writeln!(
                table,
                "| {} | {} | {:.0}% | {:.1} |",
                t.name,
                t.legs,
                100. * t.goal,
                t.points
            )?;
        }
    }
    for mind in contest.minds.iter().filter(|mind| mind.crashes > 0) {
        let (name, games) = (mind.name, mind.crashes);
        if let Some(kind) = &mind.stopped {
            writeln!(
                table,
                "\n{name} lost {games} games: an answer never ended or filled the memory in {kind}, so it lost every game from there on."
            )?;
            continue;
        }
        writeln!(
            table,
            "\n{name} lost {games} games because its code panicked."
        )?;
    }
    println!("{table}");
    fs::write(out.join("results.md"), table)?;
    Ok(())
}

pub(super) fn write_cost(out: &Path, costs: &[Cost]) -> std::result::Result<(), BoxError> {
    fs::write(out.join("cost.json"), serde_json::to_vec_pretty(costs)?)?;
    let mut table = String::from(
        "\n| Instructions per soldier and tick | Mind | Game | Captains |\n|---|---|---:|---:|\n",
    );
    for c in costs {
        writeln!(
            table,
            "| {} | {} | {:.0} | {:.1} |",
            c.kind, c.mind, c.game, c.captains
        )?;
    }
    println!("{table}");
    fs::write(out.join("cost.md"), table)?;
    Ok(())
}

//! An unranked, paired contest for commanders. See docs/scale/captains.md.
mod controls;
mod ground;
mod instructions;
mod report;
#[cfg(test)]
mod tests;
mod trial;

use super::{BoxError, games, passage, play};
use ground::Field;
use serde::Serialize;
use std::{fs, path::Path, time::Instant};
use trial::Job;

const OUT: &str = ".cache/captains";
#[derive(clap::Args)]
pub(crate) struct Options {
    /// Non-overlapping cuts per kind. Both sides play three draws of each.
    #[arg(long,default_value_t=6,value_parser=clap::value_parser!(u32).range(2..=64))]
    starts: u32,
    #[arg(long, hide = true)]
    profile: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Mind {
    Today,
    Still,
    Nearest,
}
use Mind::*;
const PAIRS: [[Mind; 2]; 4] = [
    [Today, Today],
    [Today, Still],
    [Today, Nearest],
    [Nearest, Still],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Kind {
    Open,
    Unequal,
    Passage,
    Ambush,
    Transit,
    Interruption,
}
const KINDS: [Kind; 6] = [
    Kind::Open,
    Kind::Unequal,
    Kind::Passage,
    Kind::Ambush,
    Kind::Transit,
    Kind::Interruption,
];

fn pair(kind: Kind, field: usize, draw: u64, minds: [Mind; 2]) -> [Job; 2] {
    let seed = field as u64 * 3 + draw;
    [false, true].map(|swapped| Job {
        kind,
        field,
        seed,
        minds: if swapped { [minds[1], minds[0]] } else { minds },
        swapped,
    })
}

pub(crate) fn run(options: Options) -> Result<(), BoxError> {
    let out = Path::new(OUT);
    fs::create_dir_all(out)?;
    let (stage, world) = ground::load()?;
    let source = ground::source(&world)?;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build()?;
    let fields = out.join("fields.json");
    if options.profile {
        let sets: [Vec<Field>; 2] = serde_json::from_slice(&fs::read(fields)?)?;
        return instructions::sample(&pool, source, &sets, out);
    }
    let sets = ground::draw(&stage, &world, options.starts as usize)?;
    fs::write(fields, serde_json::to_vec(&sets)?)?;
    let mut rows = Vec::new();
    let began = Instant::now();
    for kind in KINDS {
        for (i, field) in sets[usize::from(kind == Kind::Passage)].iter().enumerate() {
            for draw in 0..3 {
                for minds in PAIRS {
                    for job in pair(kind, i, draw, minds) {
                        let row = pool.install(|| {
                            trial::run(source, field, job, false)
                                .map_err(|e| format!("{job:?}: {e}"))
                        })?;
                        rows.push(row);
                    }
                }
            }
        }
        eprintln!("{kind:?} complete at {:.1}s", began.elapsed().as_secs_f64());
    }
    let seconds = began.elapsed().as_secs_f64();
    let mut table = format!(
        "# {}\n\nMap `{}`, stage `{}`. {} paired legs in {seconds:.1}s.\n\n",
        stage.name,
        stage.start.map_hash,
        stage.start.source_hash,
        rows.len()
    );
    fs::write(out.join("games.json"), serde_json::to_vec(&rows)?)?;
    report::grades(&rows, &mut table)?;
    println!("{table}");
    fs::write(out.join("results.md"), &table)?;
    drop(world);
    instructions::measure(out, &mut table)?;
    fs::write(out.join("results.md"), table)?;
    Ok(())
}

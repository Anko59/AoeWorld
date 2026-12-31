//! Frozen late games, replayed every night so that their cost can be compared from night to
//! night (#1109 step 14). Their lists come from the private draft pool.
use super::{Stored, nightly};
use crate::game_score::{self, BoxError, plan::Unwatched};
use clap::Args;
use serde::Deserialize;
use serde_json::Value;
use std::{fmt::Write as _, fs, io::Write as _, path::Path};

const PINS: &str = "gates/benchmark/reference.json";
const WORK: &str = ".cache/benchmark/reference";
const REPORTS: &str = "reports/benchmark-reference";
const DAILY: &str = "reports/benchmark-reference/daily.md";
const NIGHT: &str = "reports/benchmark-reference/night.json";
/// The issue whose comments keep the nights.
pub(crate) const ISSUE: &str = "978";

mod nights;
#[cfg(test)]
mod tests;
pub(crate) use nights::Night;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pin {
    pub(super) place: String,
    /// Only pins recorded before #3200 need the officer rename.
    #[serde(default)]
    pre_captain_titles: bool,
    /// How many of the rows of [`modes`] a night plays: the whole map watched costs hours in a
    /// large game.
    pub(super) nightly_rows: usize,
    pub(super) run: u64,
    pub(super) package_hash: String,
    pub(super) commit: String,
    pub(super) tick: u64,
    pub(super) units: usize,
}

impl Pin {
    fn read(place: &str) -> Result<Self, BoxError> {
        let pins: Vec<Self> = serde_json::from_slice(&fs::read(PINS)?)?;
        pins.into_iter()
            .find(|pin| pin.place == place)
            .ok_or_else(|| format!("{PINS} pins no late game of {place}").into())
    }

    pub(super) fn asset_name(&self) -> String {
        format!("reference-{}-{}-late.json", self.place, self.run)
    }

    pub(super) fn check(&self, bytes: &[u8]) -> Result<(), BoxError> {
        let stage: Stored = serde_json::from_slice(bytes)?;
        if stage.place != self.place
            || stage.package_hash != self.package_hash
            || stage.commit != self.commit
            || stage.stage != "late"
            || stage.tick != self.tick
            || stage.list.units.len() != self.units
            || stage.list.version != aoe_simulation::STAGE_VERSION
        {
            return Err(format!("stage does not match the pin of {} in {PINS}", self.place).into());
        }
        Ok(())
    }
}

/// A frozen list from before #3200 calls the Captain a General, its Admiral a Captain and its
/// High Admiral an Admiral. Its game stays the same, so its nights stay comparable.
pub(super) fn current_names(list: String, pre_captain_titles: bool) -> String {
    if !pre_captain_titles {
        return list;
    }
    [
        ("Admiral", "HighAdmiral"),
        ("Captain", "Admiral"),
        ("General", "Captain"),
    ]
    .iter()
    .fold(list, |list, (old, new)| {
        list.replace(&format!(r#""kind":"{old}""#), &format!(r#""kind":"{new}""#))
    })
}

/// Copy the cache's original bytes once, or fetch the frozen bytes with their draft map.
pub(crate) fn data(place: &str, freeze: bool) -> Result<(), BoxError> {
    let pin = Pin::read(place)?;
    let repository = nightly::repository();
    let pool = nightly::draft_pool(&repository)?;
    let name = pin.asset_name();
    let work = Path::new(WORK);
    if freeze {
        pool.required_asset(&nightly::archive_name(&pin.place, &pin.package_hash))?;
        let bytes = fs::read(".cache/benchmark/stages/late.json")?;
        pin.check(&bytes)?;
        if let Some(asset) = pool.asset(&name) {
            if nightly::download(&repository, asset)? != bytes {
                return Err(format!("draft asset {name} already contains different bytes").into());
            }
        } else {
            fs::create_dir_all(work)?;
            let upload = work.join(&name);
            fs::write(&upload, &bytes)?;
            nightly::gh(&[
                "release",
                "upload",
                nightly::RELEASE,
                upload.to_str().ok_or("invalid asset path")?,
                "--repo",
                &repository,
            ])?;
        }
        println!(
            "benchmark-reference: {name} in the draft pool, BLAKE3 {}",
            blake3::hash(&bytes)
        );
    } else {
        let bytes = nightly::download(&repository, pool.required_asset(&name)?)?;
        let bytes = current_names(String::from_utf8(bytes)?, pin.pre_captain_titles).into_bytes();
        pin.check(&bytes)?;
        nightly::fetch_map(
            &repository,
            &pool,
            &pin.place,
            &pin.package_hash,
            &work.join("map"),
        )?;
        let stages = work.join("stages");
        fs::create_dir_all(&stages)?;
        fs::write(stages.join("late.json"), &bytes)?;
        println!(
            "benchmark-reference: restored {name}, BLAKE3 {}",
            blake3::hash(&bytes)
        );
    }
    Ok(())
}

pub(super) struct Row {
    pub(super) number: u8,
    label: &'static str,
    pub(super) unwatched: Unwatched,
}

pub(super) fn modes(nightly: usize, probes: bool) -> impl Iterator<Item = Row> {
    [
        Row {
            number: 1,
            label: "As played",
            unwatched: Unwatched::AsPlayed,
        },
        Row {
            number: 2,
            label: "Whole map watched",
            unwatched: Unwatched::AllWatched,
        },
        Row {
            number: 3,
            label: "Unwatched units still",
            unwatched: Unwatched::Still,
        },
        Row {
            number: 4,
            label: "Unwatched economy stopped",
            unwatched: Unwatched::NoEconomy,
        },
    ]
    .into_iter()
    .take(if probes { 4 } else { nightly })
}

#[derive(Args, Debug)]
pub(crate) struct Options {
    /// The place of the frozen game to replay (`gates/benchmark/reference.json`).
    #[arg(long, default_value = "england")]
    place: String,
    /// Also run rows 3 and 4, the unwatched-unit and unwatched-economy probes.
    #[arg(long)]
    probes: bool,
}

fn play(pin: &Pin, row: &Row) -> Result<Value, BoxError> {
    let work = Path::new(WORK);
    let directory = Path::new(REPORTS).join(format!("row-{}", row.number));
    fs::create_dir_all(&directory)?;
    let out = directory.join("report.json");
    game_score::run(game_score::Options {
        package_directory: Some(work.join("map")),
        map_hash: Some(pin.package_hash.clone()),
        scenario: Some("stage-late".to_owned()),
        seats: super::Stages::read(Path::new("."))?.seats,
        ticks: None,
        seed: 1,
        late_percent: None,
        workers: vec![1, 4],
        hash_every: None,
        sample_every: None,
        no_orders: false,
        out: out.clone(),
        stage_directory: work.join("stages"),
        child: None,
        count_slice: 20,
        count_twice: false,
        snapshot_out: false,
        snapshot_in: None,
        unwatched: row.unwatched,
    })?;
    Ok(serde_json::from_slice(&fs::read(out)?)?)
}

pub(super) fn measured_window(report: &Value) -> Result<&Value, BoxError> {
    report["scenarios"][0]["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|window| {
            window["id"] == "measure"
                && window["cost"]["counted"]["per_tick"].is_u64()
                && window["cost"]["counted"]["per_tick_main"].is_u64()
        })
        .ok_or_else(|| "the reference replay did not count the measure window".into())
}

fn profile_details(report: &Value) -> Result<String, BoxError> {
    let profile = game_score::pr::ci::function_summary(report);
    if profile.is_empty() {
        return Err(
            "the reference replay has no function costs; check the line-table build".into(),
        );
    }
    Ok(format!(
        "<details><summary>Own instructions per tick by function</summary>\n\n{profile}</details>\n\n"
    ))
}

pub(crate) fn run(options: Options) -> Result<(), BoxError> {
    let pin = Pin::read(&options.place)?;
    pin.check(&fs::read(Path::new(WORK).join("stages/late.json"))?)?;
    let revision = game_score::revision();
    let short = &revision[..12.min(revision.len())];
    let mut daily = format!(
        "The frozen late game of {} ({} units) on `dev` `{short}`.",
        pin.place, pin.units
    );
    let mut summary = format!(
        "### The frozen late game of {}\n\n`{revision}`, {} listed units at source tick {} (run {}).\n\n",
        pin.place, pin.units, pin.tick, pin.run
    );
    let mut as_played = None;
    for row in modes(pin.nightly_rows, options.probes) {
        let report = play(&pin, &row)?;
        let window = measured_window(&report)?;
        let counted = &window["cost"]["counted"];
        let planning = &window["service"]["planning"];
        as_played = as_played.or(counted["per_tick"]
            .as_u64()
            .zip(counted["over_ticks"].as_u64()));
        let _ = write!(
            daily,
            " Row {} counted {} instructions/tick ({} on the main thread).",
            row.number, counted["per_tick"], counted["per_tick_main"]
        );
        let _ = writeln!(summary, "#### Row {} · {}\n", row.number, row.label);
        let _ = writeln!(
            summary,
            "{} instructions per tick, {} on the main thread. {} of {} route searches failed.\n",
            counted["per_tick"],
            counted["per_tick_main"],
            planning["failed_searches"],
            planning["route_searches"]
        );
        if let Some(phases) = counted["phases"].as_object() {
            summary.push_str("| Phase | Instructions per tick |\n| --- | ---: |\n");
            for (phase, cost) in phases {
                let _ = writeln!(summary, "| {phase} | {cost} |");
            }
            summary.push('\n');
        }
        summary.push_str(&profile_details(&report)?);
    }
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        fs::OpenOptions::new()
            .append(true)
            .open(path)?
            .write_all(summary.as_bytes())?;
    }
    fs::write(Path::new(REPORTS).join("summary.md"), summary)?;
    fs::write(DAILY, daily + "\n")?;
    let (per_tick, over) = as_played.ok_or("the reference counted no row")?;
    let night = Night {
        run: 0,
        list: pin.asset_name(),
        sha: short.to_owned(),
        units: pin.units as u64,
        per_tick,
        over,
        place: pin.place,
    };
    fs::write(NIGHT, serde_json::to_vec(&night)?)?;
    Ok(())
}

/// Posts the night once, also when a failed job is tried again, and fails when it costs much
/// more than the nights before it.
pub(crate) fn post() -> Result<(), BoxError> {
    let repository = nightly::repository();
    let run: u64 = std::env::var("GITHUB_RUN_ID")?.parse()?;
    let mut night: Night = serde_json::from_slice(&fs::read(NIGHT)?)?;
    night.run = run;
    // Anybody may write on the issue: only the workflow's own comments are nights.
    let told = nightly::gh(&[
        "api",
        &format!("repos/{repository}/issues/{ISSUE}/comments?per_page=100"),
        "--paginate",
        "--jq",
        ".[] | select(.user.login == \"github-actions[bot]\") | .body | @json",
    ])?;
    let earlier: Vec<Night> = String::from_utf8_lossy(&told)
        .lines()
        .filter_map(|line| serde_json::from_str::<String>(line).ok())
        .filter_map(|body| Night::read(&body))
        .collect();
    let dearer = night.dearer(&earlier);
    let told = |before: &Night| before.run == run && before.list == night.list;
    if !earlier.iter().any(told) {
        let line = fs::read_to_string(DAILY)?;
        let alarm = dearer
            .as_ref()
            .map(|words| format!("\n\n**{words}**"))
            .unwrap_or_default();
        let body = format!(
            "{} [Nightly run {run}](https://github.com/{repository}/actions/runs/{run}).{alarm}\n\n{}",
            line.trim(),
            night.mark()?
        );
        let path = Path::new(REPORTS).join("comment.md");
        fs::write(&path, body)?;
        nightly::gh(&[
            "issue",
            "comment",
            ISSUE,
            "--repo",
            &repository,
            "--body-file",
            path.to_str().ok_or("invalid report path")?,
        ])?;
    }
    dearer.map_or(Ok(()), |words| Err(words.into()))
}

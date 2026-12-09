//! The frozen late stage of England, restored from the private draft pool (#1109 step 14).
use super::{Stored, nightly};
use crate::game_score::{self, BoxError, plan::Unwatched};
use clap::Args;
use serde::Deserialize;
use serde_json::Value;
use std::{fmt::Write as _, fs, io::Write as _, path::Path};

const PIN: &str = "gates/benchmark/reference.json";
const WORK: &str = ".cache/benchmark/reference";
const REPORTS: &str = "reports/benchmark-reference";
const DAILY: &str = "reports/benchmark-reference/daily.md";
const ISSUE: &str = "978";

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pin {
    pub(super) run: u64,
    pub(super) place: String,
    pub(super) package_hash: String,
    pub(super) commit: String,
    pub(super) tick: u64,
    pub(super) units: usize,
}

impl Pin {
    fn read() -> Result<Self, BoxError> {
        Ok(serde_json::from_slice(&fs::read(PIN)?)?)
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
            return Err(format!("stage does not match the reference pin in {PIN}").into());
        }
        Ok(())
    }
}

/// Copy the cache's original bytes once, or fetch the frozen bytes with their draft map.
pub(crate) fn data(freeze: bool) -> Result<(), BoxError> {
    let pin = Pin::read()?;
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

pub(super) fn modes(probes: bool) -> impl Iterator<Item = Row> {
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
    .take(if probes { 4 } else { 2 })
}

#[derive(Args, Debug)]
pub(crate) struct Options {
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
        parallel: false,
        out: out.clone(),
        stage_directory: work.join("stages"),
        survey_chokes: false,
        survey_at: Vec::new(),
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
        "<details><summary>Folded instructions per tick by function</summary>\n\n{profile}</details>\n\n"
    ))
}

pub(crate) fn run(options: Options) -> Result<(), BoxError> {
    let pin = Pin::read()?;
    pin.check(&fs::read(Path::new(WORK).join("stages/late.json"))?)?;
    let revision = game_score::revision();
    let short = &revision[..12.min(revision.len())];
    let mut daily = format!("England late reference on `dev` `{short}`.");
    let mut summary = format!(
        "### England late reference\n\n`{revision}`, {} listed units at source tick {} (run {}).\n\n",
        pin.units, pin.tick, pin.run
    );
    for row in modes(options.probes) {
        let report = play(&pin, &row)?;
        let window = measured_window(&report)?;
        let counted = &window["cost"]["counted"];
        let planning = &window["service"]["planning"];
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
        if let Some(table) = report["table"].as_str() {
            let _ = writeln!(
                summary,
                "<details><summary>Game score rows</summary>\n\n```text\n{table}\n```\n\n</details>\n"
            );
        }
    }
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        fs::OpenOptions::new()
            .append(true)
            .open(path)?
            .write_all(summary.as_bytes())?;
    }
    fs::write(Path::new(REPORTS).join("summary.md"), summary)?;
    fs::write(DAILY, daily + "\n")?;
    Ok(())
}

/// Post at most once for this nightly run, including when a failed job is retried.
pub(crate) fn post() -> Result<(), BoxError> {
    let repository = nightly::repository();
    let run: u64 = std::env::var("GITHUB_RUN_ID")?.parse()?;
    let marker = format!("<!-- england-reference-run-{run} -->");
    let existing = nightly::gh(&[
        "api",
        &format!("repos/{repository}/issues/{ISSUE}/comments?per_page=100"),
        "--paginate",
        "--jq",
        &format!(".[] | select(.body | contains(\"{marker}\")) | .id"),
    ])?;
    if String::from_utf8_lossy(&existing).trim().is_empty() {
        let line = fs::read_to_string(DAILY)?;
        let body = format!(
            "{} [Nightly run {run}](https://github.com/{repository}/actions/runs/{run}).\n\n{marker}",
            line.trim()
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
    Ok(())
}

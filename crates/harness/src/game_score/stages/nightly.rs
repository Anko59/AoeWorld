//! The commands the nightly workflow runs around `benchmark-stages` (#1109, step 5b).
//!
//! - `plan`: the place of the day, its map and the key of the game code. The run id distinguishes nights.
//! - `fetch`: the map of the place, from its archive in the private draft release
//!   `benchmark-pool`, refused if that release is not a draft.
//! - `summary`: the morning summary, from the stage lists the chain wrote.
use super::{Stored, place_of_the_day};
use crate::game_score::pool::{Locations, Pool};
use serde::Deserialize;
use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The private draft release that holds the archived maps of the pool.
pub(super) const RELEASE: &str = "benchmark-pool";

#[derive(Debug, PartialEq)]
pub(crate) struct Planned {
    pub(crate) place: String,
    pub(crate) package_hash: String,
    pub(crate) key: String,
    /// The commit the key was read at: every leg plays exactly that code.
    pub(crate) sha: String,
    /// The archive of the place's map in the draft release.
    pub(crate) archive: String,
}

pub(crate) fn archive_name(place: &str, package_hash: &str) -> String {
    format!(
        "{place}-{}.tar.gz",
        &package_hash[..16.min(package_hash.len())]
    )
}

/// What tonight plays, for the day `day` (days since 1970).
pub(crate) fn plan(root: &Path, day: u64) -> Result<Planned> {
    let (locations, pool) = (Locations::read(root)?, Pool::read(root)?);
    let place = place_of_the_day(&locations, &pool, day).ok_or("the pool has no good place")?;
    let package_hash = pool
        .places
        .iter()
        .find(|pooled| pooled.id == place)
        .map(|pooled| pooled.package_hash.clone())
        .ok_or("the place of the day is not in the pool")?;
    // The game code, and the stages it is kept at: a change to either is another game.
    let stages = fs::read(root.join(super::STAGES))?;
    let key = format!(
        "{}-{}",
        crate::game_score::pr::game_key(root, "HEAD", &package_hash)?,
        &blake3::hash(&stages).to_hex()[..12]
    );
    let sha = String::from_utf8(
        Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(root)
            .output()?
            .stdout,
    )?
    .trim()
    .to_owned();
    Ok(Planned {
        archive: archive_name(&place, &package_hash),
        place,
        package_hash,
        key,
        sha,
    })
}

/// Appends `name=value` lines to the file GitHub Actions reads a step's outputs from, if any.
fn outputs(lines: &[(&str, &str)]) -> Result<()> {
    for (name, value) in lines {
        println!("{name}={value}");
    }
    if let Some(path) = std::env::var_os("GITHUB_OUTPUT") {
        let mut file = fs::OpenOptions::new().append(true).open(path)?;
        for (name, value) in lines {
            writeln!(file, "{name}={value}")?;
        }
    }
    Ok(())
}

pub(crate) fn run_plan() -> Result<()> {
    let root = std::env::current_dir()?;
    let planned = plan(&root, super::days_since_1970())?;
    outputs(&[
        ("place", &planned.place),
        ("package_hash", &planned.package_hash),
        ("key", &planned.key),
        ("sha", &planned.sha),
        ("archive", &planned.archive),
    ])
}

pub(super) fn gh(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("gh").args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "gh {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(output.stdout)
}

pub(super) fn repository() -> String {
    std::env::var("GITHUB_REPOSITORY").unwrap_or_else(|_| "Anko59/AoeWorld".into())
}

#[derive(Deserialize)]
pub(super) struct DraftPool {
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    id: u64,
}

impl DraftPool {
    pub(super) fn asset(&self, name: &str) -> Option<u64> {
        self.assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| asset.id)
    }

    pub(super) fn required_asset(&self, name: &str) -> Result<u64> {
        self.asset(name)
            .ok_or_else(|| format!("release {RELEASE} has no asset {name}").into())
    }
}

pub(super) fn draft_pool(repository: &str) -> Result<DraftPool> {
    // `gh` 2.23 (the job image) has no `--slurp`: each page is filtered to the one release.
    let filter = format!(
        ".[] | select(.tag_name == \"{RELEASE}\") | {{draft, assets: [.assets[] | {{name, id}}]}}"
    );
    let found = gh(&[
        "api",
        &format!("repos/{repository}/releases?per_page=100"),
        "--paginate",
        "--jq",
        &filter,
    ])?;
    let release: DraftPool = String::from_utf8_lossy(&found)
        .lines()
        .next()
        .map(serde_json::from_str)
        .transpose()?
        .ok_or_else(|| format!("no release {RELEASE} is visible to this token"))?;
    // The maps carry a CC BY-SA 4.0 layer: a release that is public must not be used.
    if !release.draft {
        return Err(format!("release {RELEASE} is not a draft: it must never be published").into());
    }
    Ok(release)
}

pub(super) fn download(repository: &str, asset: u64) -> Result<Vec<u8>> {
    gh(&[
        "api",
        &format!("repos/{repository}/releases/assets/{asset}"),
        "-H",
        "Accept: application/octet-stream",
    ])
}

/// Downloads and unpacks the map of `place` into `out`; refuses a release that is not a draft.
pub(crate) fn run_fetch(place: &str, package_hash: &str, out: &Path) -> Result<()> {
    let repository = repository();
    let release = draft_pool(&repository)?;
    fetch_map(&repository, &release, place, package_hash, out)
}

pub(super) fn fetch_map(
    repository: &str,
    release: &DraftPool,
    place: &str,
    package_hash: &str,
    out: &Path,
) -> Result<()> {
    let name = archive_name(place, package_hash);
    let bytes = download(repository, release.required_asset(&name)?)?;
    fs::create_dir_all(out)?;
    let archive = out.join(&name);
    fs::write(&archive, bytes)?;
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(out)
        .status()?;
    fs::remove_file(&archive)?;
    if !status.success() || !out.join(format!("{package_hash}.json")).is_file() {
        return Err(format!("the archive {name} does not hold the map {package_hash}").into());
    }
    // A pool left behind by a change of the map schema (#1304): say so at once, before a leg
    // builds and fails on the map.
    let manifest = out.join(format!("{package_hash}.json"));
    if let Some(stale) = crate::game_score::pr::stale_schema(&manifest) {
        return Err(format!("the map of {place} in release {RELEASE}: {stale}").into());
    }
    eprintln!("benchmark-nightly: map of {place} in {}", out.display());
    Ok(())
}

/// The morning summary of the lists in `directory`, in Markdown.
pub(crate) fn summary(stored: &[Stored]) -> String {
    let Some(first) = stored.first() else {
        return "### Nightly benchmark game\n\nNo stage was written: the game did not reach its first stage.\n".to_owned();
    };
    let mut out = format!(
        "### Nightly benchmark game\n\nPlace `{}`, map `{}`, commit `{}`.\n\n| stage | tick | players | buildings | units |\n|---|---|---|---|---|\n",
        first.place,
        &first.package_hash[..12.min(first.package_hash.len())],
        &first.commit[..12.min(first.commit.len())]
    );
    for one in stored {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            one.stage,
            one.tick,
            one.list.players.len(),
            one.list.buildings.len(),
            one.list.units.len()
        );
    }
    if stored.iter().any(|one| one.stage == "checkpoint") {
        out.push_str("\nThe chain ran out of jobs before the last stage: the last line is where it stopped.\n");
    }
    out
}

pub(super) fn finish(root: &Path, directory: &Path) -> Result<String> {
    let mut stored: Vec<Stored> = Vec::new();
    let mut paths: Vec<PathBuf> = fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    for path in paths
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
    {
        stored.push(serde_json::from_slice(&fs::read(path)?)?);
    }
    stored.sort_by_key(|one| one.tick);
    // The film job has its own copy of the map notes; every pull request restores what stays here.
    let moments = directory.join(super::notes::moments::FOLDER);
    let unfinished = directory.join("league/resume").is_dir();
    let mut missing_lists = false;
    if !unfinished
        && directory.join("league/result.json").is_file()
        && !directory.join("checkpoint.json").exists()
        && stored.iter().all(|stage| stage.ai_game)
    {
        let result: serde_json::Value =
            serde_json::from_slice(&fs::read(directory.join("league/result.json"))?)?;
        // The leg artifact is sufficient even when GitHub has evicted all
        // private lists. Never promote a trial or an unfinished result.
        let stages = super::Stages::read(root)?;
        let late = stages.stages.last().ok_or("no final stage")?.tick;
        if result["result"]["ended_at_tick"].as_u64() != Some(late) {
            return Err("league game did not reach the final tick".into());
        }
        missing_lists = stages.stages.iter().any(|expected| {
            !stored
                .iter()
                .any(|s| s.stage == expected.id && s.tick == expected.tick)
        });
        let run = result["run"]
            .as_u64()
            .ok_or("missing nightly game number")?;
        let map = result["map_hash"]
            .as_str()
            .ok_or("missing nightly game map")?;
        crate::game_score::fidelity::keep_night(&moments, run, map)?;
    } else {
        let _ = fs::remove_dir_all(moments);
    }
    let _ = fs::remove_file(directory.join(super::notes::FILE));
    let mut text = if stored.is_empty() && missing_lists {
        String::from("### Nightly benchmark game\n")
    } else {
        summary(&stored)
    };
    if missing_lists {
        let warning = "The game finished, but private stage lists are missing. PR benchmarks keep the previous complete set.";
        eprintln!("::warning::{warning}");
        let _ = writeln!(text, "\n{warning}");
    }
    let league = directory.join("league");
    if unfinished {
        text.push_str("\nThe league ran out of legs before the last stage.\n");
    }
    if league.exists() {
        text.push_str(&super::league::report(&league)?);
        // Pull requests need only the ordinary stage lists.
        fs::remove_dir_all(league)?;
    }
    Ok(text)
}

pub(crate) fn run_summary(directory: &Path) -> Result<()> {
    let text = finish(&std::env::current_dir()?, directory)?;
    print!("{text}");
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        fs::OpenOptions::new()
            .append(true)
            .open(path)?
            .write_all(text.as_bytes())?;
    }
    Ok(())
}

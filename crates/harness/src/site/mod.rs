//! `make site`: the public pages of AoeWorld's numbers (docs/site.md).
//!
//! The history lives on the `site-data` branch as JSON lines ([`store`]);
//! `site build` turns it into static pages and checks that nothing private would be published
//! ([`guard`]).
mod changes;
mod collect;
pub(crate) mod contest;
pub(crate) mod game;
mod guard;
mod look;
mod night;
mod pages;
mod plain;
mod scale;
pub(crate) mod store;
#[cfg(test)]
mod tests;
mod tournament;
pub(crate) mod unseen;

use std::{
    fs,
    path::{Path, PathBuf},
};
use store::Row;

/// Where the history and the pages go by default.
const DATA: &str = ".cache/site-data";
const OUT: &str = "reports/site";

/// What the pages are drawn from.
pub(crate) struct Site {
    pub(crate) generated_at: String,
    pub(crate) tracked: Vec<game::Tracked>,
    /// In time order, each with its stretch number (`list`).
    pub(crate) stage_rows: Vec<Row>,
    pub(crate) stretches: Vec<game::Stretch>,
    pub(crate) ci_runs: Vec<Row>,
    pub(crate) ci_jobs: Vec<Row>,
    pub(crate) client: Vec<Row>,
    pub(crate) daily: Vec<Row>,
    pub(crate) pulls: Vec<Row>,
    /// Every merged pull request in time order, and the videos with a still picture.
    pub(crate) notes: Vec<Row>,
    pub(crate) stills: std::collections::BTreeSet<String>,
    pub(crate) unseen: Vec<Row>,
    /// The replays of the frozen late games, a row for each every night.
    pub(crate) nights: Vec<Row>,
    /// The newest film of the nightly game: its place and its line.
    pub(crate) night: Option<(String, String)>,
}

#[derive(clap::Subcommand)]
pub(crate) enum Command {
    /// Render the pages of the history in DATA into OUT, then check OUT.
    Build {
        #[arg(long)]
        data: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
        /// First check out `site-data` as it is on `origin` into DATA (the Pages job).
        #[arg(long)]
        checkout: bool,
    },
    /// Add what GitHub knows now to the history (DATA, a worktree of the
    /// `site-data` branch); in GitHub Actions only, commit and push that branch.
    Collect {
        #[arg(long)]
        data: Option<PathBuf>,
    },
    /// Publish the AI tournament's results for `ai.html` (the `ai-results` branch).
    Tournament(tournament::Options),
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// An argument, else its variable (`make site` passes them through the
/// environment, never shell text; an empty variable counts as unset), else a default.
fn pick(arg: Option<PathBuf>, variable: &str, default: Option<&str>) -> Result<PathBuf> {
    arg.or_else(|| {
        std::env::var_os(variable)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    })
    .or_else(|| default.map(PathBuf::from))
    .ok_or_else(|| format!("set {variable}").into())
}

pub(crate) fn run(root: &Path, command: Command) -> Result<()> {
    match command {
        Command::Build {
            data,
            out,
            checkout,
        } => {
            let data = root.join(pick(data, "SITE_DATA", Some(DATA))?);
            if checkout {
                collect::branch::checkout(root, &data, false)?;
                // Without the film the pages are still worth publishing.
                match collect::reader(root).and_then(|reader| night::fetch(&reader, &data)) {
                    Ok(found) => println!("site: a film of the nightly game: {found}"),
                    Err(error) => eprintln!("site: the film of the nightly game: {error}"),
                }
                let fetched = collect::reader(root)
                    .and_then(|reader| contest::pictures::fetch(&reader, &data));
                match fetched {
                    Ok(found) => println!("site: pictures of the contests' scenes: {found}"),
                    Err(error) => eprintln!("site: the pictures of the contests' scenes: {error}"),
                }
            }
            build(root, &data, &root.join(pick(out, "SITE_OUT", Some(OUT))?))
        }
        Command::Collect { data } => {
            collect_command(root, &root.join(pick(data, "SITE_DATA", Some(DATA))?))
        }
        Command::Tournament(options) => tournament::run(options),
    }
}

fn read(data: &Path, name: &str) -> Result<Vec<Row>> {
    let source = store::source(name).ok_or(format!("unknown source {name}"))?;
    Ok(store::read(data, source)?)
}

/// The site's inputs: the history in `data`, the tracked rows and the pool of `root`.
pub(crate) fn load(root: &Path, data: &Path, now: String) -> Result<Site> {
    let tracked = game::tracked(&fs::read_to_string(root.join("gates/benchmark/rows.json"))?)?;
    let names = game::places(
        &fs::read_to_string(root.join("gates/benchmark/pool.json")).unwrap_or_default(),
    );
    let mut stage_rows = read(data, "stage_rows")?;
    let order = game::number_stretches(&mut stage_rows);
    let stretches = game::stretches(&stage_rows, &order, &names);
    Ok(Site {
        generated_at: now,
        tracked,
        stretches,
        stage_rows,
        ci_runs: read(data, "ci_runs")?,
        ci_jobs: read(data, "ci_jobs")?,
        client: read(data, "client_rows")?,
        daily: read(data, "daily_counts")?,
        pulls: read(data, "pulls")?,
        notes: read(data, "notes")?,
        stills: changes::stored(data),
        unseen: read(data, "unseen")?,
        nights: read(data, "nights")?,
        night: night::stored(data),
    })
}

/// The build replaces `out` whole, so it must be missing, empty, or an earlier
/// output of the build (it holds [`guard::MARK`]), and apart from the history.
fn replaceable(data: &Path, out: &Path) -> Result<()> {
    let absolute = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (data, out_path) = (absolute(data), absolute(out));
    if data.starts_with(&out_path) || out_path.starts_with(&data) {
        return Err(format!(
            "site: the output {} and the history {} overlap",
            out.display(),
            data.display()
        )
        .into());
    }
    let empty = match fs::read_dir(out) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => true,
    };
    if empty || out.join(guard::MARK).is_file() {
        return Ok(());
    }
    Err(format!(
        "site: {} holds files the build did not write; give SITE_OUT a new or empty directory",
        out.display()
    )
    .into())
}

/// Writes the pages and the allowed data files into `out`, replacing it, and
/// fails when the guard finds anything that may not be published.
pub(crate) fn write(site: &Site, data: &Path, out: &Path) -> Result<()> {
    replaceable(data, out)?;
    if out.exists() {
        fs::remove_dir_all(out)?;
    }
    fs::create_dir_all(out.join("data"))?;
    fs::write(out.join(".nojekyll"), "")?;
    fs::write(out.join(guard::MARK), "")?;
    for (file, html) in pages::render(site) {
        fs::write(out.join(file), html)?;
    }
    look::write(out)?;
    changes::write(&site.notes, &site.stills, data, out)?;
    if site.night.is_some() {
        night::write(data, out)?;
    }
    contest::write(&pages::layout::nav(contest::NAME, site), data, out)?;
    fs::create_dir_all(out.join("ai"))?;
    fs::write(
        out.join(tournament::NAME),
        tournament::page(&pages::layout::nav(tournament::NAME, site)),
    )?;
    for (file, text) in tournament::FILES {
        let to = out.join(file);
        fs::create_dir_all(to.parent().unwrap_or(out))?;
        fs::write(to, text)?;
    }
    for source in store::SOURCES {
        let from = store::path(data, source);
        if from.is_file() {
            fs::copy(&from, store::path(out, source))?;
        }
    }
    let problems = guard::check(out);
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "site: {} file(s) may not be published, nothing to deploy:\n  {}",
        problems.len(),
        problems.join("\n  ")
    )
    .into())
}

/// Checks out `site-data` into `data`, collects, and, only in GitHub Actions
/// (the collector job of `site.yml`), commits and pushes the branch. A run
/// anywhere else leaves the result in `data` for `make site`.
fn collect_command(root: &Path, data: &Path) -> Result<()> {
    collect::branch::checkout(root, data, true)?;
    let reader = collect::reader(root)?;
    let collected = collect::run(root, data, &reader);
    // Kept with the history, since GitHub forgets an artifact after ninety days.
    match contest::fetch(&reader, data) {
        Ok(found) => println!("site collect: new results of the Captains' tournament: {found}"),
        Err(error) => eprintln!("site collect: the Captains' tournament: {error}"),
    }
    if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
        let message = format!(
            "site data: run {}",
            std::env::var("GITHUB_RUN_ID").unwrap_or_else(|_| "local".into())
        );
        let pushed = collect::branch::publish(data, &message)?;
        println!(
            "site collect: {}",
            if pushed {
                "site-data pushed"
            } else {
                "nothing new"
            }
        );
    } else {
        println!(
            "site collect: outside GitHub Actions, {} is left as it is",
            data.display()
        );
    }
    Ok(collected?)
}

fn build(root: &Path, data: &Path, out: &Path) -> Result<()> {
    let now = crate::ci_report::calendar::iso(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs() as i64,
    );
    let site = load(root, data, now)?;
    write(&site, data, out)?;
    look::letters(root, out)?;
    println!(
        "site: {} stage rows, {} CI runs, {} pull requests -> {}",
        site.stage_rows.len(),
        site.ci_runs.len(),
        site.pulls.len(),
        out.join("index.html").display()
    );
    Ok(())
}

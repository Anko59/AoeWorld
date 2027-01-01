//! Ship a clean branch after one independent review.
mod ci;
pub(crate) mod compare;
mod delivery;
mod describe;
pub(crate) mod film;
pub(crate) mod git;
mod github;
mod issues;
mod levels;
pub(crate) mod lock;
mod metrics;
pub(crate) mod run;
mod showcase;
#[cfg(test)]
mod tests;

pub(crate) use github::account::{gh as gh_command, run as gh};
use std::{
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(clap::Subcommand)]
pub(crate) enum Commands {
    Ship {
        #[arg(long)]
        draft: bool,
    },
    ShipWatch,
    Review,
    /// File an out-of-scope task as a deduplicated GitHub issue.
    Issue,
    /// List open issues in priority order.
    Next,
    /// Check a pull request description (SHIP_BODY, SHIP_TITLE, SHIP_VIDEO, SHIP_PICTURES) without shipping.
    DescribeCheck,
    LevelStats,
    LevelFloor,
    /// Screenshot bookmarked cameras on the build before and after the change (COMPARE_*).
    Compare,
    /// Film a recorded game through the real client (FILM_*, docs/spectator.md).
    Film,
    /// Build, start or keep current the shared dev server (docs/dev-server.md).
    DevServer,
    /// Print the shared dev server's revision, port, uptime and prepared maps.
    DevServerStatus,
    /// Stop the shared dev server and its compare view servers.
    DevServerStop,
    /// Record the showcase video of SHOWCASE_STORYBOARD (docs/showcase.md).
    Showcase,
    /// Validate a showcase storyboard without starting Docker or speech requests.
    ShowcaseCheck,
    /// Voice NARRATE_LINES onto the video NARRATE_VIDEO, written to SHOWCASE_OUT (docs/showcase.md).
    ShowcaseNarrate,
    /// Print the `agent-session` steps of a headless agent log (SESSION=<jsonl>).
    ShowcaseSession,
    /// File labelled issues for nightly failures (NIGHTLY_RESULTS).
    NightlyTriage,
    /// Rewrite the tracking issue of CI on dev from the latest runs of ci.yml (docs/issues.md).
    DevCiStatus,
}

pub(crate) fn execute(command: Commands) -> Result<()> {
    let root = PathBuf::from(git::git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    match command {
        Commands::Ship { .. } | Commands::Review | Commands::DescribeCheck => {
            publish(&root, command)
        }
        Commands::LevelStats | Commands::LevelFloor => {
            let levels = levels::Levels::embedded().ok_or("invalid gates/levels.json")?;
            if matches!(command, Commands::LevelStats) {
                println!("{}", levels::stats::read(&root, levels)?.table(levels));
            } else {
                let change = levels::Change::collect_working(&root, levels, "dev", false)?;
                let floor = levels.floor(&change);
                println!("{}", floor.level.name());
                eprintln!(
                    "{} ({} uncommitted files)",
                    floor.reason, change.uncommitted
                );
            }
            Ok(())
        }
        Commands::Film => film::execute(&root),
        Commands::Compare => compare::execute(&root),
        Commands::DevServer => crate::devserver::start(&root),
        Commands::DevServerStatus => crate::devserver::status(&root),
        Commands::DevServerStop => crate::devserver::stop(&root),
        Commands::Showcase => showcase::make(&root).map(|_| ()),
        Commands::ShowcaseCheck => showcase::check(&root),
        Commands::ShowcaseNarrate => showcase::narrate_video(&root).map(|_| ()),
        Commands::ShowcaseSession => {
            let log = std::env::var("SESSION").ok().filter(|v| !v.is_empty());
            let log = log.ok_or("SESSION is unset: run `make showcase-session SESSION=<jsonl>`")?;
            showcase::session::run(Path::new(&log))
        }
        Commands::ShipWatch => {
            let head = git::git(&root, &["rev-parse", "HEAD"])?;
            ci::watch(&root, &head)
        }
        Commands::Issue => issues::issue(&root),
        Commands::Next => issues::next(&root),
        Commands::NightlyTriage => issues::triage::execute(&root),
        Commands::DevCiStatus => issues::dev_ci::execute(&root),
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn publish(root: &Path, command: Commands) -> Result<()> {
    use crate::planning::ship_issue::references;
    if !matches!(command, Commands::DescribeCheck) && !crate::agents::main_session() {
        return Err("only a main session can ship".into());
    }
    let title = references(&env("SHIP_TITLE").ok_or("set SHIP_TITLE")?);
    if title.chars().count() > 256 || title.contains(['\n', '\r']) {
        return Err("give a one-line title of at most 256 characters".into());
    }
    let source = fs::read_to_string(env("SHIP_BODY").ok_or("set SHIP_BODY to a Markdown file")?)?;
    if source.trim().is_empty() || source.len() > 60_000 || source.contains('\0') {
        return Err("give a nonempty description up to 60,000 bytes".into());
    }
    let video = env("SHIP_VIDEO").map(PathBuf::from);
    let probe = video
        .as_deref()
        .map(|p| github::probe_video(root, p))
        .transpose()?;
    let pictures = env("SHIP_PICTURES").unwrap_or_default();
    let mut media = github::pictures(&pictures)?;
    media.splice(0..0, video);
    let issues = env("SHIP_ISSUE")
        .map(|text| crate::planning::ship_issue::numbers(&text))
        .transpose()?
        .unwrap_or_default();
    let body = description(&source, issues);
    let levels = levels::Levels::embedded().ok_or("invalid gates/levels.json")?;
    let template = describe::Template::parse(&body, levels)?;
    for notice in closure_notices(&body) {
        eprintln!("{notice}");
    }
    let check = matches!(command, Commands::DescribeCheck);
    let (_, base) = git::base(root, "dev", !check)?;
    let change = levels::Change::collect_working(root, levels, "dev", false)?;
    github::shows_itself(&change, media.len(), &pictures)?;
    let (problems, floor) =
        describe::level_problems(template.level, levels, &change, probe.map(Some));
    if !problems.is_empty() {
        return Err(problems.join("\n").into());
    }
    let rows = levels.spec(template.level).metrics;
    eprintln!(
        "Level {} (floor {}, {} metrics)",
        template.level.name(),
        floor.level.name(),
        rows.name()
    );
    if check {
        return Ok(());
    }
    let subject = git::subject(root)?;
    crate::planning::experiment::guard::refuse_ship(&subject.branch)?;
    if subject.head == base {
        return Err("no changes to ship".into());
    }
    let start = std::time::SystemTime::now();
    let report = crate::review::review(root, &base, &subject.head, &title, &body)?;
    eprintln!("{}", report.markdown());
    let delivery = delivery::record(root, &subject, &report, start, &body)?;
    if !report.passed() {
        return Err("independent review did not pass".into());
    }
    if matches!(command, Commands::Review) {
        return Ok(());
    }
    if git::subject(root)? != subject {
        return Err("checkout changed during review, ship again".into());
    }
    let draft = matches!(command, Commands::Ship { draft: true })
        || env("SHIP_DRAFT").as_deref() == Some("1");
    let render = |seconds, gates: &str| -> Result<String> {
        let metrics = metrics::table(root, &base, &subject.head, seconds, rows)?;
        let distribution = levels::stats::summary_line(root, levels);
        Ok(describe::render(
            &template,
            &report,
            &describe::Evidence {
                head: &subject.head,
                floor: &floor,
                distribution: &distribution,
                metrics: &metrics,
                gates,
            },
        ))
    };
    github::publish(root, &subject, &title, render, &media, &delivery, draft)
}

/// Read the resolved body so Refs overrides both sources of closing requests.
fn closure_notices(body: &str) -> Vec<String> {
    body.lines()
        .filter_map(|line| directive(line, "Closes"))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|n| format!("Merge closes #{n}. To keep it open, add a standalone `Refs #{n}` line to SHIP_BODY."))
        .collect()
}

fn directive(line: &str, verb: &str) -> Option<u64> {
    let (word, n) = line.trim().split_once(" #")?;
    let number = n
        .parse::<u64>()
        .ok()
        .filter(|&i| i > 0 && i.to_string() == n)?;
    word.eq_ignore_ascii_case(verb).then_some(number)
}

/// Only an author's standalone Closes line or SHIP_ISSUE requests closure.
/// Keep a handwritten link in its own Markdown context. Refs wins in either order.
fn description(body: &str, mut issues: Vec<u64>) -> String {
    use crate::planning::ship_issue::references;
    let keep: std::collections::BTreeSet<_> =
        body.lines().filter_map(|l| directive(l, "Refs")).collect();
    let mut out = String::new();
    for (line, safe) in body.lines().zip(references(body).lines()) {
        if let Some(n) = directive(line, "Closes").filter(|n| !keep.contains(n)) {
            issues.retain(|i| *i != n);
            out.push_str(line);
        } else {
            out.push_str(safe);
        }
        out.push('\n');
    }
    for n in issues.into_iter().filter(|n| !keep.contains(n)) {
        out.push_str(&format!("\nCloses #{n}\n"));
    }
    out
}

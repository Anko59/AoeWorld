//! `make measure ISSUE=N` (docs/scale/measure.md): the owner's save replay at the merge base and
//! at the head, one before/after table, posted on issue N. Inputs stay outside Git, in
//! `AOE_MEASURE_INPUTS` (mounted read-only into the replay container), described by its
//! `measure.json`: `{"save": …, "package": …, "recording": …}`, paths relative to that directory.
mod table;
#[cfg(test)]
mod tests;

use crate::ship::git::{self, Result};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

/// What `make save-replay` prints when another long job holds the slot: wait and retry.
const BUSY: [&str; 4] = [
    "long job busy",
    "refusing immediately",
    "slots are in use",
    "error: busy",
];
/// Retries while busy, two minutes apart: four hours.
const TRIES: u32 = 120;

struct Inputs {
    dir: PathBuf,
    save: PathBuf,
    package: PathBuf,
    recording: PathBuf,
}

fn inputs() -> Result<Inputs> {
    let dir = std::env::var_os("AOE_MEASURE_INPUTS")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .ok_or("make measure needs AOE_MEASURE_INPUTS: the absolute directory of the save, its package and the recording")?;
    let spec: Value = serde_json::from_str(
        &fs::read_to_string(dir.join("measure.json"))
            .map_err(|e| format!("{}/measure.json: {e}", dir.display()))?,
    )
    .map_err(|e| format!("measure.json: {e}"))?;
    let path = |field: &str| -> Result<PathBuf> {
        let relative = spec
            .get(field)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("measure.json needs \"{field}\""))?;
        let path = dir.join(relative);
        path.exists()
            .then_some(path)
            .ok_or_else(|| format!("measure.json {field}: {relative} does not exist"))
    };
    Ok(Inputs {
        save: path("save")?,
        package: path("package")?,
        recording: path("recording")?,
        dir,
    })
}

/// The inputs as `tree`'s replay container sees them: the read-only mount when its Makefile has
/// it, else hard links in `tree/.cache/measure/inputs` (a merge base older than `make measure`).
fn visible(tree: &Path, inputs: &Inputs) -> Result<Inputs> {
    let make = fs::read_to_string(tree.join("make/profiling.mk")).unwrap_or_default();
    if make.contains("AOE_MEASURE_INPUTS") {
        return Ok(Inputs {
            dir: inputs.dir.clone(),
            save: inputs.save.clone(),
            package: inputs.package.clone(),
            recording: inputs.recording.clone(),
        });
    }
    let copy = tree.join(".cache/measure/inputs");
    if !copy.exists() {
        let parent = copy.parent().unwrap_or(tree);
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        let status = Command::new("cp")
            .args(["-al"])
            .arg(&inputs.dir)
            .arg(&copy)
            .status()
            .map_err(|e| format!("cp -al: {e}"))?;
        if !status.success() {
            return Err(format!(
                "cp -al {} {}: failed (another filesystem?)",
                inputs.dir.display(),
                copy.display()
            ));
        }
    }
    let moved = |path: &Path| copy.join(path.strip_prefix(&inputs.dir).unwrap_or(path));
    Ok(Inputs {
        save: moved(&inputs.save),
        package: moved(&inputs.package),
        recording: moved(&inputs.recording),
        dir: copy.clone(),
    })
}

/// One replay in `tree` with `workers`, retried while another long job runs; its report.
fn replay(tree: &Path, inputs: &Inputs, workers: u32, label: &str) -> Result<Value> {
    let inputs = &visible(tree, inputs)?;
    let out = format!(".cache/measure/{label}.json");
    let log = tree.join(format!(".cache/measure/{label}.log"));
    fs::create_dir_all(tree.join(".cache/measure")).map_err(|e| e.to_string())?;
    let args = format!(
        "--save {} --package-directory {} --recording {} --runs 1 --workers {workers} --out {out}",
        inputs.save.display(),
        inputs.package.display(),
        inputs.recording.display()
    );
    for _ in 0..TRIES {
        println!("measure: {label}: make save-replay in {}", tree.display());
        let output = Command::new("make")
            .current_dir(tree)
            .args(["--no-print-directory", "save-replay"])
            .arg(format!("AOE_SAVE_REPLAY_ARGS={args}"))
            .arg(format!("AOE_MEASURE_INPUTS={}", inputs.dir.display()))
            .output()
            .map_err(|e| format!("make save-replay: {e}"))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        fs::write(&log, &text).map_err(|e| e.to_string())?;
        // The replay rewrites the scale page's generated table; the measurement is the report.
        let _ = git::git(tree, &["checkout", "--", "docs/scale/match.md"]);
        if output.status.success() {
            let report = fs::read_to_string(tree.join(&out)).map_err(|e| format!("{out}: {e}"))?;
            return serde_json::from_str(&report).map_err(|e| format!("{out}: {e}"));
        }
        if !BUSY.iter().any(|b| text.contains(b)) {
            return Err(format!(
                "{label}: make save-replay failed; log {}",
                log.display()
            ));
        }
        thread::sleep(Duration::from_secs(120));
    }
    Err(format!(
        "{label}: the long-job slot stayed busy for four hours"
    ))
}

/// The merge base checked out, detached, in `.cache/measure/base` of this checkout.
fn base_tree(root: &Path, base: &str) -> Result<PathBuf> {
    let tree = root.join(".cache/measure/base");
    if tree.join(".git").exists() {
        git::git(&tree, &["checkout", "--detach", "-q", base])?;
    } else {
        fs::create_dir_all(root.join(".cache/measure")).map_err(|e| e.to_string())?;
        let path = tree.display().to_string();
        git::git(root, &["worktree", "add", "--detach", "-q", &path, base])?;
    }
    Ok(tree)
}

/// A save that names civilisations is replayed with their rules: the merge base gets a copy of
/// this checkout's catalogue. One from before civilisations would play them as none.
fn lend_catalogue(root: &Path, base: &Path, save: &Path) -> Result<()> {
    let card = save.with_extension("json");
    let text = fs::read_to_string(&card).map_err(|e| format!("{}: {e}", card.display()))?;
    let card: Value = serde_json::from_str(&text).map_err(|e| format!("save card: {e}"))?;
    if card["civilisations"].is_null() {
        return Ok(());
    }
    if !base.join("gates/benchmark/civilisations.blake3").is_file() {
        return Err("measure: the merge base is older than civilisations".into());
    }
    let catalogue = "local-assets/civilisations.json";
    fs::create_dir_all(base.join("local-assets"))
        .and_then(|()| fs::copy(root.join(catalogue), base.join(catalogue)))
        .map_err(|e| format!("measure: {catalogue} did not reach the merge base: {e}"))?;
    Ok(())
}

/// `make measure`: issue `MEASURE_ISSUE`, this clean checkout against its merge base with dev.
pub(crate) fn run() -> Result<()> {
    let issue: u64 = std::env::var("MEASURE_ISSUE")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse().ok())
        .ok_or("make measure needs ISSUE=<number>: the Task or Story the table is posted on")?;
    let root = PathBuf::from(git::git(Path::new("."), &["rev-parse", "--show-toplevel"])?);
    if !git::git(&root, &["status", "--porcelain"])?.is_empty() {
        return Err("make measure measures the head commit: commit or stash first".into());
    }
    let inputs = inputs()?;
    git::git(&root, &["fetch", "-q", "origin", "dev"])?;
    let head = git::git(&root, &["rev-parse", "--short=12", "HEAD"])?;
    let base = git::git(&root, &["merge-base", "origin/dev", "HEAD"])?;
    let short = base.chars().take(12).collect::<String>();
    let base_tree = base_tree(&root, &base)?;
    lend_catalogue(&root, &base_tree, &inputs.save)?;
    let base_report = replay(&base_tree, &inputs, 1, "base-1")?;
    let head_report = replay(&root, &inputs, 1, "head-1")?;
    let six = replay(&root, &inputs, 6, "head-6")?;
    let repository = git::origin_repository(&root)?;
    let body = gh(
        &root,
        &[
            "issue",
            "view",
            &issue.to_string(),
            "--repo",
            &repository,
            "--json",
            "body",
            "--jq",
            ".body",
        ],
    )?;
    let reports = table::Reports {
        base: &base_report,
        head: &head_report,
        head_six: &six,
    };
    let text = table::render(
        issue,
        (&short, &head),
        &reports,
        &table::named_counters(&body),
    );
    let file = root.join(format!(".cache/measure/{issue}.md"));
    fs::write(&file, &text).map_err(|e| e.to_string())?;
    println!("{text}");
    gh(
        &root,
        &[
            "api",
            "--method",
            "POST",
            &format!("repos/{repository}/issues/{issue}/comments"),
            "-F",
            &format!("body=@{}", file.display()),
            "--silent",
        ],
    )?;
    println!("measure: posted on #{issue}");
    Ok(())
}

fn gh(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("gh")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "gh {}: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

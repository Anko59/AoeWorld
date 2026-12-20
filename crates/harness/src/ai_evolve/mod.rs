//! `make ai-evolve`: one step of the agent loop of #2316 (task 16). A proposer command
//! writes a code candidate module; the loop records the idea, builds the harness
//! with it (timing the incremental build), plays fixed paired seeds with `ai-games`
//! (candidate on the first seat, reference on the other, rotated) and stores the idea
//! record beside the game lines in `<records>/<id>/`.
pub mod candidates;
mod record;
#[cfg(test)]
mod tests;

use clap::Args;
use record::{Idea, MODULES, Proposal, registry_module, valid_name};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

type BoxError = Box<dyn std::error::Error>;

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// Proposer command (run through `sh -c`). It gets AOE_EVOLVE_ID, AOE_EVOLVE_PARENT and
    /// AOE_EVOLVE_DIR (where to write `<name>.rs`, exporting `pub static CANDIDATE`) and
    /// prints one JSON line {"name","module","idea"}.
    #[arg(long)]
    proposer: String,
    /// Idea id; names the records directory.
    #[arg(long)]
    id: Option<String>,
    /// Idea this one descends from.
    #[arg(long, default_value = "default")]
    parent: String,
    /// Where the proposer writes candidate modules and the generated registry list lives.
    #[arg(long, default_value = "crates/harness/src/ai_evolve/candidates")]
    candidate_dir: PathBuf,
    /// Records directory; one subdirectory per idea.
    #[arg(long, default_value = ".cache/ai-evolve")]
    records: PathBuf,
    /// Build command (run through `sh -c`) producing the harness with the candidate.
    #[arg(long, default_value = "cargo build --release --locked -p aoe-harness")]
    build: String,
    /// The harness binary the build produces; it plays the games.
    #[arg(long, default_value = "target/release/aoe-harness")]
    harness_bin: PathBuf,
    /// Registry name seated instead of the proposed one. For tests whose build is a stub.
    #[arg(long, hide = true)]
    play_as: Option<String>,
    /// Fixed seeds played, starting at --seed; each is played twice (rotated).
    #[arg(long, default_value_t = 4)]
    games: u32,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[arg(long, default_value_t = 128)]
    side_tiles: u32,
    #[arg(long, default_value_t = 2400)]
    ticks: u64,
    #[arg(long, default_value_t = 600)]
    sample_ticks: u64,
}

pub fn run(options: Options) -> Result<(), BoxError> {
    let id = options.id.clone().unwrap_or_else(|| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        format!("idea-{now}")
    });
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("--id may hold only letters, digits, - and _".into());
    }
    let dir = options.records.join(&id);
    fs::create_dir_all(&dir)?;
    fs::create_dir_all(&options.candidate_dir)?;

    let proposal = propose(&options, &id)?;
    let source = options.candidate_dir.join(format!("{}.rs", proposal.name));
    let source_hash = blake3::hash(&fs::read(&source)?).to_hex().to_string();
    let mut idea = Idea {
        id: id.clone(),
        parent: options.parent.clone(),
        name: proposal.name.clone(),
        module: proposal.module,
        idea: proposal.idea,
        source_hash,
        proposer: options.proposer.clone(),
        build_ms: None,
        incremental: None,
        games: None,
    };
    write_idea(&dir, &idea)?;

    write_registry(&options.candidate_dir)?;
    idea.incremental = Some(options.harness_bin.exists());
    let started = Instant::now();
    shell(&options.build, "build")?;
    idea.build_ms = Some(u64::try_from(started.elapsed().as_millis())?);
    write_idea(&dir, &idea)?;

    // Fixed paired seeds: candidate on seat 0 and reference on seat 1, then swapped.
    let seats = dir.join("seats.json");
    let code = options.play_as.as_deref().unwrap_or(&idea.name);
    fs::write(&seats, format!(r#"[{{"code":"{code}"}},{{}}]"#))?;
    let out = dir.join("games.jsonl");
    let status = Command::new(&options.harness_bin)
        .arg("ai-games")
        .args(["--rotate", "--seats", "2"])
        .args(["--games", &options.games.to_string()])
        .args(["--seed", &options.seed.to_string()])
        .args(["--side-tiles", &options.side_tiles.to_string()])
        .args(["--ticks", &options.ticks.to_string()])
        .args(["--sample-ticks", &options.sample_ticks.to_string()])
        .arg("--candidates")
        .arg(&seats)
        .arg("--out")
        .arg(&out)
        .arg("--packages")
        .arg(dir.join("maps"))
        .status()?;
    if !status.success() {
        return Err(format!("ai-games failed for {id}: {status}").into());
    }
    idea.games = Some(fs::read_to_string(&out)?.lines().count());
    write_idea(&dir, &idea)?;
    eprintln!(
        "ai-evolve: {id} ({} replaces {}) built in {} ms, {} games in {}",
        idea.name,
        idea.module,
        idea.build_ms.unwrap_or(0),
        idea.games.unwrap_or(0),
        dir.display()
    );
    Ok(())
}

fn propose(options: &Options, id: &str) -> Result<Proposal, BoxError> {
    let output = Command::new("sh")
        .args(["-c", &options.proposer])
        .env("AOE_EVOLVE_ID", id)
        .env("AOE_EVOLVE_PARENT", &options.parent)
        .env("AOE_EVOLVE_DIR", &options.candidate_dir)
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(format!("proposer failed: {}", output.status).into());
    }
    let text = String::from_utf8(output.stdout)?;
    let line = text.lines().rev().find(|l| !l.trim().is_empty());
    let proposal: Proposal = serde_json::from_str(line.ok_or("proposer printed no JSON line")?)?;
    if !valid_name(&proposal.name) {
        return Err(format!("invalid candidate name {:?}", proposal.name).into());
    }
    if !MODULES.contains(&proposal.module.as_str()) {
        return Err(format!("unknown module {:?}; one of {MODULES:?}", proposal.module).into());
    }
    if !options
        .candidate_dir
        .join(format!("{}.rs", proposal.name))
        .is_file()
    {
        return Err(format!("proposer wrote no {}.rs", proposal.name).into());
    }
    Ok(proposal)
}

/// List every candidate module in the directory in the generated registry module.
fn write_registry(dir: &Path) -> Result<(), BoxError> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "rs" {
                return None;
            }
            path.file_stem()?.to_str().map(str::to_owned)
        })
        .filter(|n| valid_name(n))
        .collect();
    names.sort();
    fs::write(dir.join("mod.rs"), registry_module(&names))?;
    Ok(())
}

fn write_idea(dir: &Path, idea: &Idea) -> Result<(), BoxError> {
    fs::write(dir.join("idea.json"), serde_json::to_vec_pretty(idea)?)?;
    Ok(())
}

fn shell(command: &str, what: &str) -> Result<(), BoxError> {
    let status = Command::new("sh").args(["-c", command]).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed: {status}").into())
    }
}

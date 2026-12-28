//! Optional play build. Only the pinned, owner-authored league batch is trusted.
//! No manifest, build script or executable comes from the archive.
pub(crate) mod night;
#[cfg(test)]
mod tests;
use super::BoxError;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const ARCHIVE: &str = "https://github.com/Anko59/AoeWorld-ais.git";

#[derive(Deserialize)]
struct Batch {
    revision: String,
    entries: Vec<Bot>,
}

#[derive(Deserialize)]
struct Bot {
    id: String,
    name: String,
    family: String,
    level: String,
    rating: f64,
    error: f64,
    hz: f64,
}

fn checkout(path: &Path, revision: &str) -> Result<(), BoxError> {
    if !path.exists() {
        let status = Command::new("git")
            .args(["init", "--bare", "--quiet"])
            .arg(path)
            .status()?;
        if !status.success() {
            return Err("cannot create AI cache".into());
        }
    }
    let git = || {
        let mut cmd = Command::new("git");
        cmd.current_dir(path);
        cmd
    };
    if !git()
        .args(["cat-file", "-e", revision])
        .output()?
        .status
        .success()
        && !git()
            .args(["fetch", "--depth=1", ARCHIVE, revision])
            .status()?
            .success()
    {
        return Err("cannot fetch pinned AI revision".into());
    }
    Ok(())
}

fn read(repo: &Path, object: &str) -> Result<Vec<u8>, BoxError> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["show", object])
        .output()?;
    if !out.status.success() {
        return Err(format!("missing {object}").into());
    }
    Ok(out.stdout)
}

fn source(repo: &Path, revision: &str, bot: &Bot, dir: &Path) -> Result<(), BoxError> {
    let prefix = format!("{revision}:ais/{}", bot.id);
    let meta: Value = serde_json::from_slice(&read(repo, &format!("{prefix}/candidate.json"))?)?;
    eligible(&meta, bot)?;
    let tree = format!("{prefix}/src");
    extract(repo, &tree, dir)
}

fn eligible(meta: &Value, bot: &Bot) -> Result<(), BoxError> {
    if meta["id"] != bot.id
        || meta["state"] != "active"
        || meta["author"]["by"] != ""
        || meta["kind"] == "guest"
        || !matches!(bot.level.as_str(), "light" | "middle")
        || meta["decision_hz"].as_f64() != Some(bot.hz)
    {
        return Err("ineligible card".into());
    }
    Ok(())
}

fn extract(repo: &Path, tree: &str, dir: &Path) -> Result<(), BoxError> {
    let list = Command::new("git")
        .current_dir(repo)
        .args(["ls-tree", "-r", "--name-only", tree])
        .output()?;
    if !list.status.success() {
        return Err("missing source tree".into());
    }
    for path in std::str::from_utf8(&list.stdout)?.lines() {
        if path != "ai.rs" && !(path.starts_with("ai/") && path.ends_with(".rs")) {
            continue;
        }
        if !path
            .split('/')
            .all(|part| !part.starts_with('.') && !part.is_empty())
        {
            return Err("invalid module path".into());
        }
        let target = dir.join("src").join(path);
        fs::create_dir_all(target.parent().ok_or("missing source directory")?)?;
        fs::write(target, read(repo, &format!("{tree}/{path}"))?)?;
    }
    Ok(())
}

fn check(home: &Path, program: &Path, hz: f64) -> Result<(), BoxError> {
    let harness = std::env::current_exe()?;
    let seats = home.join("seats.json");
    let out = home.join("game.jsonl");
    let spec = json!([{"command":[program],"decision_hz":hz},{"command":[harness,"ai-seat"]}]);
    fs::write(&seats, spec.to_string())?;
    let game = Command::new(&harness)
        .args([
            "ai-games",
            "--games",
            "1",
            "--seed",
            "5",
            "--side-tiles",
            "128",
            "--ticks",
            "300",
            "--sample-ticks",
            "50",
            "--workers",
            "1",
            "--programs",
        ])
        .arg(seats)
        .arg("--out")
        .arg(&out)
        .output()?;
    if !game.status.success() {
        return Err("short game failed".into());
    }
    let row: Value = serde_json::from_slice(&fs::read(out)?)?;
    let seat = &row["programs"]["seats"][0];
    if !seat.is_object() || seat.get("forfeit").is_some() {
        return Err("forfeit in short game".into());
    }
    Ok(())
}

/// Share dependencies across checks and the play binary. Every bot gets a
/// separate crate root so its original crate-relative module paths work.
fn compile(root: &Path, dir: &Path, name: &str, dependencies: &str) -> Result<PathBuf, BoxError> {
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
autobins = false
build = false
[workspace]
[[bin]]
name = "{name}"
path = "src/main.rs"
[dependencies]
aoe-sdk = {{ path = "{}/crates/sdk" }}
aoe-ai = {{ path = "{}/crates/ai" }}
{dependencies}
"#,
        root.display(),
        root.display()
    );
    fs::write(dir.join("Cargo.toml"), manifest)?;
    fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock"))?;
    let target = root.join("target");
    let output = Command::new("cargo")
        .current_dir(dir)
        .args(["build", "--offline", "--release", "--target-dir"])
        .arg(&target)
        .output()?;
    let log = target.join(format!("{name}.build.log"));
    fs::write(&log, &output.stderr)?;
    if !output.status.success() {
        return Err(format!("build failed, see {}", log.display()).into());
    }
    Ok(target.join("release").join(name))
}

fn qualify(
    root: &Path,
    repo: &Path,
    revision: &str,
    bot: &Bot,
    dir: &Path,
) -> Result<(), BoxError> {
    source(repo, revision, bot, dir)?;
    let program = program(root, dir, &bot.id)?;
    check(dir, &program, bot.hz)
}

fn program(root: &Path, dir: &Path, id: &str) -> Result<PathBuf, BoxError> {
    fs::write(
        dir.join("src/lib.rs"),
        r#"#![forbid(unsafe_code)]
mod ai;
pub fn player() -> Box<dyn aoe_sdk::program::Player + Send + Sync> { Box::new(ai::new()) }
pub fn check() -> std::io::Result<()> {
    aoe_sdk::program::play(&mut aoe_ai::program::Diplomat::new(player()))
}
"#,
    )?;
    fs::write(
        dir.join("src/main.rs"),
        format!("fn main() -> std::io::Result<()> {{ {id}::check() }}"),
    )?;
    compile(root, dir, id, "")
}

fn link(root: &Path, dir: &Path, bots: &[&Bot]) -> Result<PathBuf, BoxError> {
    let mut dependencies = format!(
        r#"aoe-server = {{ path = "{}/crates/server" }}
axum = "0.8"
tokio = {{ version = "1", features = ["macros", "rt-multi-thread", "signal"] }}
tracing = "0.1"
tracing-subscriber = {{version = "0.3", features = ["env-filter"]}}
"#,
        root.display()
    );
    let mut entries = String::new();
    for bot in bots {
        let id = &bot.id;
        dependencies += &format!("{id} = {{ path = \"../{id}\" }}\n");
        let level = if bot.level == "light" {
            "Light"
        } else {
            "Middle"
        };
        entries += &format!(
            "Entry {{id:{id:?}, name:{:?}, family:Some({:?}), level: Level::{level}, rating:{:?}, uncertainty:{:?}, play: Play::Pool {{decision_hz:{:?},make:{id}::player}}}},\n",
            bot.name, bot.family, bot.rating, bot.error, bot.hz
        );
    }
    let code = format!(
        r#"use aoe_ai::levels::{{install_pool, Entry, Level, Play}};
mod server {{
    include!({:?});
    pub fn launch() {{ main() }}
}}
fn main() {{
    install_pool(&[{entries}]).expect("invalid AI pool");
    server::launch();
}}
"#,
        root.join("crates/server/src/main.rs")
    );
    fs::create_dir_all(dir.join("src"))?;
    fs::write(dir.join("src/main.rs"), code)?;
    compile(root, dir, "aoe-server-pool", &dependencies)
}

pub(super) fn build() -> Result<(), BoxError> {
    let batch: Batch = serde_json::from_str(include_str!("batch.json"))?;
    let root = std::env::current_dir()?;
    let repo = root.join(".cache/ai-pool.git");
    checkout(&repo, &batch.revision)?;
    let temp = tempfile::Builder::new()
        .prefix("pool-")
        .tempdir_in(root.join("target"))?;
    let mut kept = Vec::new();
    for bot in &batch.entries {
        if bot.id.is_empty()
            || !bot
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err("invalid AI id".into());
        }
        let dir = temp.path().join(&bot.id);
        match qualify(&root, &repo, &batch.revision, bot, &dir) {
            Ok(()) => kept.push(bot),
            Err(error) => eprintln!("pool: omitted {} ({error})", bot.id),
        }
    }
    let program = link(&root, &temp.path().join("play"), &kept)?;
    println!("{} pool AIs in {}", kept.len(), program.display());
    Ok(())
}

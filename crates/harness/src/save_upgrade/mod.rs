//! Offline one-shot conversion using only the current checkout.
mod import;
// Also written into the exporter checkout, which uses all of it.
#[allow(dead_code)]
mod shift;
use clap::Args;
use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[cfg(test)]
mod tests;

#[derive(Args, Debug)]
pub(crate) struct Options {
    /// Path to a copy of the old .save, with its .json and .statistics alongside.
    #[arg(long)]
    source: PathBuf,
    /// New directory for the converted files. Its parent must exist.
    #[arg(long)]
    output: PathBuf,
    /// The civilisation pack (civilisations.json) the save's game was built from.
    /// Only a snapshot 78 save needs it, for its imported units' DAT classes.
    #[arg(long)]
    pack: Option<PathBuf>,
}

pub(crate) fn run(options: Options) -> Result<()> {
    let source = fs::canonicalize(options.source)?;
    if source.extension().is_none_or(|value| value != "save") || !source.is_file() {
        return Err("--source must be an existing .save file".into());
    }
    match fs::symlink_metadata(&options.output) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
        Ok(_) => return Err(format!("output already exists: {}", options.output.display()).into()),
    }
    let pack = options.pack.map(fs::canonicalize).transpose()?;
    let save = import::upgrade(&source, &options.output, pack.as_deref())?;
    println!(
        "Upgraded to save {} / snapshot {} at {}",
        aoe_server::SAVE_VERSION,
        aoe_simulation::WORLD_SNAPSHOT_VERSION,
        save.display()
    );
    Ok(())
}

/// Builds the exporter from the current HEAD and runs it on `source`, a save of
/// the given (already checked) snapshot version.
fn export(source: &Path, intermediate: &Path, pack: Option<&Path>, snapshot: u16) -> Result<()> {
    let cache = std::path::absolute(".cache/save-upgrade")?;
    fs::create_dir_all(&cache)?;
    let staging = tempfile::Builder::new()
        .prefix("exporter-")
        .tempdir_in(&cache)?;
    unpack(staging.path())?;
    patch(staging.path(), include_str!("codes.patch"))?;
    if snapshot == 78 {
        patch(staging.path(), include_str!("layout.patch"))?;
    }
    let core = staging.path().join("crates/core/src");
    fs::write(core.join("upgrade_shift.rs"), include_str!("shift.rs"))?;
    let mut lib = fs::OpenOptions::new()
        .append(true)
        .open(core.join("lib.rs"))?;
    lib.write_all(b"\npub mod upgrade_shift;\n")?;
    let server = staging.path().join("crates/server/src");
    fs::create_dir_all(server.join("bin"))?;
    fs::write(
        server.join("bin/aoe-save-export.rs"),
        include_str!("main.rs"),
    )?;
    fs::write(
        server.join("gameplay_match/saves/upgrade_export.rs"),
        include_str!("export.rs"),
    )?;
    let mut saves = fs::OpenOptions::new()
        .append(true)
        .open(server.join("gameplay_match/saves.rs"))?;
    saves.write_all(b"\nmod upgrade_export;\n")?;
    let mut command = Command::new("cargo");
    command
        .current_dir(staging.path())
        .env("CARGO_TARGET_DIR", cache.join("offline-target"))
        .args([
            "--config",
            "profile.dev.debug=0",
            "run",
            "--locked",
            "--jobs",
            "1",
            "-p",
            "aoe-server",
            "--bin",
            "aoe-save-export",
            "--",
        ])
        .arg(source)
        .arg(intermediate);
    command.args(pack);
    let status = command.status()?;
    require_success(status, "offline save exporter")
}

fn unpack(target: &Path) -> Result<()> {
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", "HEAD"])
        .stdout(Stdio::piped())
        .spawn()?;
    let pipe = archive
        .stdout
        .take()
        .ok_or("git archive stdout is unavailable")?;
    let extracted = Command::new("tar")
        .current_dir(target)
        .args(["-xf", "-"])
        .stdin(pipe)
        .status();
    require_success(archive.wait()?, "git archive of the current source")?;
    require_success(extracted?, "extracting the current source")
}

fn patch(staging: &Path, manifest: &str) -> Result<()> {
    let mut process = Command::new("patch")
        .current_dir(staging)
        .args(["--batch", "--forward", "--fuzz=0", "-p1"])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = process
        .stdin
        .take()
        .ok_or("serialization patch stdin is unavailable")?;
    let written = input.write_all(manifest.as_bytes());
    drop(input);
    require_success(process.wait()?, "applying the offline serialization patch")?;
    Ok(written?)
}

fn require_success(status: std::process::ExitStatus, task: &str) -> Result<()> {
    if status.success() {
        Ok(())
    } else {
        Err(format!("{task} exited with {status}").into())
    }
}

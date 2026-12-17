//! Build the pinned legacy writer only when a named intermediate is needed.
mod import;

use clap::Args;
use std::{
    error::Error,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LEGACY_MAIN: &str = include_str!("legacy/main.rs");
const LEGACY_EXPORT: &str = include_str!("legacy/export.rs");

/// A dev build whose save writer this upgrader can reproduce. `envelope` is the
/// first field of its `.save`; `snapshot` is the world snapshot inside it.
/// Add the next source here together with its migration in `import.rs`.
struct Source {
    envelope: u16,
    snapshot: u16,
    revision: &'static str,
    manifest: &'static str,
}

const WORLD_77: Source = Source {
    envelope: 62,
    snapshot: 77,
    revision: "f061715fd499899562665eecb0838007f863f454",
    manifest: include_str!("legacy/v62/spy.patch"),
};

const SOURCES: &[Source] = &[
    Source {
        envelope: 47,
        snapshot: 53,
        revision: "ab7a1af338791e56b86646c27713bd17cfab535d",
        manifest: include_str!("legacy/v47/dependencies.patch"),
    },
    Source {
        envelope: 52,
        snapshot: 58,
        revision: "0b58ffc84790ce5987d74d5003007f4796252eae",
        manifest: include_str!("legacy/v52/dependencies.patch"),
    },
];
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[cfg(test)]
mod tests;

#[derive(Args, Debug)]
pub(crate) struct Options {
    /// Path to a copy of the old .save, with its .json and .statistics alongside.
    #[arg(long)]
    source: PathBuf,
    /// Named export to create or reuse for envelopes 47 and 52.
    #[arg(long)]
    intermediate: Option<PathBuf>,
    /// New directory for the converted files. Its parent must exist.
    #[arg(long)]
    output: PathBuf,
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
    let save = if envelope(&source)? == 62 {
        import::upgrade_77(&source, &options.output)?
    } else {
        let intermediate = options
            .intermediate
            .ok_or("--intermediate is required for named exports")?;
        upgrade_named(&source, intermediate, &options.output)?
    };
    println!(
        "Upgraded to save {} / snapshot {} at {}",
        aoe_server::SAVE_VERSION,
        aoe_simulation::WORLD_SNAPSHOT_VERSION,
        save.display()
    );
    Ok(())
}

fn upgrade_named(source: &Path, intermediate: PathBuf, output: &Path) -> Result<PathBuf> {
    let intermediate = std::path::absolute(intermediate)?;
    match fs::symlink_metadata(&intermediate) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            export(source, &intermediate, source_for(source)?)?;
        }
        Err(error) => return Err(error.into()),
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Err("--intermediate must be a regular file".into()),
    }
    import::import_legacy_save(&intermediate, source, output)
}

fn envelope(save: &Path) -> Result<u16> {
    let mut head = [0u8; 3];
    let read = fs::File::open(save)?.read(&mut head)?;
    let envelope = postcard::take_from_bytes::<u16>(&head[..read])
        .map_err(|error| format!("could not read the save envelope version: {error}"))?
        .0;
    Ok(envelope)
}

fn source_for(save: &Path) -> Result<&'static Source> {
    let envelope = envelope(save)?;
    SOURCES
        .iter()
        .find(|source| source.envelope == envelope)
        .ok_or_else(|| {
            let known = SOURCES.iter().map(|source| source.envelope.to_string());
            format!(
                "no pinned writer for save envelope {envelope}; supported: {}",
                known.collect::<Vec<_>>().join(", ")
            )
            .into()
        })
}

fn export(source: &Path, intermediate: &Path, writer: &Source) -> Result<()> {
    let cache = std::path::absolute(".cache/save-upgrade")?;
    fs::create_dir_all(&cache)?;
    let legacy = tempfile::Builder::new()
        .prefix("exporter-")
        .tempdir_in(&cache)?;
    unpack(legacy.path(), writer.revision)?;
    patch(legacy.path(), writer.manifest)?;
    let server = legacy.path().join("crates/server/src");
    fs::create_dir_all(server.join("bin"))?;
    fs::write(server.join("bin/aoe-save-export.rs"), LEGACY_MAIN)?;
    fs::write(
        server.join("gameplay_match/saves/upgrade_export.rs"),
        if writer.envelope == 62 {
            include_str!("legacy/v62/export.rs")
        } else {
            LEGACY_EXPORT
        },
    )?;
    let mut saves = fs::OpenOptions::new()
        .append(true)
        .open(server.join("gameplay_match/saves.rs"))?;
    saves.write_all(b"\nmod upgrade_export;\n")?;
    let status = Command::new("cargo")
        .current_dir(legacy.path())
        .env("CARGO_TARGET_DIR", cache.join("legacy-target"))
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
        .arg(intermediate)
        .arg(writer.envelope.to_string())
        .arg(writer.snapshot.to_string())
        .status()?;
    require_success(status, "pinned save exporter")
}

fn unpack(target: &Path, revision: &str) -> Result<()> {
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", revision])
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
    require_success(archive.wait()?, "git archive of the pinned save writer")?;
    require_success(extracted?, "extracting the pinned save writer")
}

fn patch(legacy: &Path, manifest: &str) -> Result<()> {
    let mut process = Command::new("patch")
        .current_dir(legacy)
        .args(["--batch", "--forward", "--fuzz=0", "-p1"])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = process
        .stdin
        .take()
        .ok_or("dependency patch stdin is unavailable")?;
    let written = input.write_all(manifest.as_bytes());
    drop(input);
    require_success(process.wait()?, "applying the pinned writer dependencies")?;
    Ok(written?)
}

fn require_success(status: std::process::ExitStatus, task: &str) -> Result<()> {
    if status.success() {
        Ok(())
    } else {
        Err(format!("{task} exited with {status}").into())
    }
}

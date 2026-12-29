//! Offline one-shot conversion using only the current checkout.
mod import;
use clap::Args;
use std::{error::Error, fs, path::PathBuf};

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
    let save = import::upgrade(&source, &options.output)?;
    println!(
        "Upgraded to save {} / snapshot {} at {}",
        aoe_server::SAVE_VERSION,
        aoe_simulation::WORLD_SNAPSHOT_VERSION,
        save.display()
    );
    Ok(())
}

/// Materialise a current copy only for a verified league input that needs
/// conversion. Leave the signed-off source and its manifest untouched.
pub(crate) fn league_copy(source: PathBuf, bytes: &[u8], destination: PathBuf) -> Result<PathBuf> {
    if import::is_source(bytes) {
        import::upgrade(&source, &destination)
    } else {
        Ok(source)
    }
}

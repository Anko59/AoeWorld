//! `--record`: the game is written down while it is played, to watch it later
//! (docs/spectator.md).
use super::{BoxError, Options};
use aoe_ai::Config;
use aoe_core::TileRect;
use aoe_server::{
    HeadlessMatch, HeadlessPlan,
    replay::{Marks, RecordTo},
};

/// A recording is one game in one folder.
pub(super) fn check(options: &Options) -> Result<(), BoxError> {
    if options.events.is_some() && options.games != 1 {
        return Err("--events takes one game: --games 1".into());
    }
    if options.save_to.is_some() && options.games != 1 {
        return Err("--save-to takes one game: --games 1".into());
    }
    let Some(folder) = &options.record else {
        return Ok(());
    };
    if options.games != 1 || options.rotate || options.corpus.is_some() {
        return Err("--record takes one game: --games 1, no --rotate, no --corpus".into());
    }
    if folder.join("orders.jsonl").exists() {
        return Err(format!("{} already holds a recorded game", folder.display()).into());
    }
    Ok(())
}

/// The game of `plan`, recorded when `--record` names a folder.
pub(super) async fn start(
    options: &Options,
    plan: &HeadlessPlan,
    configs: &[Config],
    cut: Option<TileRect>,
) -> Result<HeadlessMatch, BoxError> {
    let drawn = options.civilisations.as_deref();
    let Some(folder) = &options.record else {
        return Ok(HeadlessMatch::start_on_region_with(plan, Some(configs), cut, drawn).await?);
    };
    let to = RecordTo {
        folder: folder.clone(),
        revision: revision(),
        marks: Marks::default(),
    };
    Ok(HeadlessMatch::start_recorded(plan, Some(configs), cut, drawn, &to).await?)
}

/// The checked out revision: only its simulation plays the recording again.
fn revision() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(|| "unknown".to_owned(), |text| text.trim().to_owned())
}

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
    if options
        .observe_reference
        .is_some_and(|id| usize::from(id) >= options.seats)
    {
        return Err("reference seat outside the field".into());
    }
    if options.events.is_some() && options.games != 1 {
        return Err("--events takes one game: --games 1".into());
    }
    if options.save_to.is_some() && options.games != 1 {
        return Err("--save-to takes one game: --games 1".into());
    }
    if options.save_end.is_some() && options.games != 1 {
        return Err("--save-end takes one game: --games 1".into());
    }
    let Some(folder) = &options.record else {
        return Ok(());
    };
    if options.games != 1 {
        return Err("--record takes one game: --games 1".into());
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
    if let Some(path) = &options.from_end {
        let bytes = std::fs::read(path)?;
        return Ok(HeadlessMatch::from_snapshot(plan, &bytes, cut, Some(configs)).await?);
    }
    let drawn = options.civilisations.as_deref();
    let Some(folder) = &options.record else {
        let roster = drawn.map(|path| (path, options.seat_civilisations.as_slice()));
        return Ok(HeadlessMatch::start_on_region_with(plan, Some(configs), cut, roster).await?);
    };
    let to = RecordTo {
        folder: folder.clone(),
        revision: revision(),
        marks: Marks::default(),
    };
    Ok(HeadlessMatch::start_recorded(plan, Some(configs), cut, drawn, &to).await?)
}

/// `--save-end`: the world as the game left it, and beside it when that was and who is left.
pub(super) async fn save_end(game: &HeadlessMatch, path: &std::path::Path) -> Result<(), BoxError> {
    let (tick, players) = game.seats_now().await;
    let seats: Vec<u16> = players.iter().map(|player| player.0).collect();
    std::fs::write(path, game.snapshot_bytes().await?)?;
    let mut beside = path.as_os_str().to_owned();
    beside.push(".json");
    let told = serde_json::json!({"tick": tick, "seats": seats});
    std::fs::write(std::path::PathBuf::from(beside), told.to_string())?;
    Ok(())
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

pub(super) async fn play(
    game: &HeadlessMatch,
    options: &Options,
    from: u64,
) -> Result<aoe_server::GameResult, BoxError> {
    use crate::game_score::ranked::Monitor;
    use std::time::Duration;

    let mut monitor = if let Some(seat) = options.observe_reference {
        Some(
            game.gameplay()
                .inspect_scale_world(|world| Monitor::start(world, options.seats, seat))
                .await,
        )
    } else {
        None
    };
    let mut observe = |world: &aoe_simulation::GameWorld, spent: Duration| {
        if let Some(monitor) = &mut monitor {
            monitor.tick(world, spent);
        }
    };
    let result = game
        .play_observed(
            from + options.ticks,
            options.sample_ticks,
            2,
            1_000_000,
            Duration::from_secs(1),
            if options.observe_reference.is_some() {
                Some(&mut observe)
            } else {
                None
            },
        )
        .await?;
    if let Some(monitor) = monitor {
        let publish = async {
            let report = monitor.finish(game).await?;
            std::fs::write(
                options.out.with_extension("metrics.json"),
                serde_json::to_vec(&report)?,
            )?;
            Ok::<_, BoxError>(())
        };
        if let Err(error) = publish.await {
            eprintln!("Could not record game metrics: {error}");
        }
    }
    Ok(result)
}

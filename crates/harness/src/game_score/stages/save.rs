//! `make benchmark-stage-from-save`: a stage list from one of the owner's saves, so a real game
//! (France 11-25, Eurasia 11-30) is played like a stage of the nightly benchmark game on any later
//! code, without converting its save across format changes again. The save is restored by the
//! ordinary loader, the list taken from its world, and written as `<out>/<stage>.json` for that
//! save's map. Then `make game-score GAME_SCORE_ARGS="--scenario stage-<stage> --map-hash <hash>
//! --package-directory <packages> --stage-directory <out>"` plays it.
use super::Stored;
use aoe_server::GameplayService;
use clap::Args;
use std::{fs, path::PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Args, Debug)]
pub(crate) struct Options {
    /// The save: `<saves directory>/<id>.save`, its card `<id>.json` beside it.
    #[arg(long)]
    save: PathBuf,
    /// The directory that holds the save's map package.
    #[arg(long)]
    package_directory: PathBuf,
    /// The stage the list stands for, which names the scenario that plays it.
    #[arg(long, value_parser = ["early", "middle", "late"])]
    stage: String,
    /// The name of the game, for the report (for example `eurasia-11-30`).
    #[arg(long)]
    place: String,
    /// Where the list goes, in a directory of its own per game: `<out>/<place>/<stage>.json`.
    #[arg(long, default_value = ".cache/benchmark/saved-stages")]
    out: PathBuf,
}

/// The map hash a save's card names.
pub(super) fn map_hash(card: &str) -> Result<String> {
    let card: serde_json::Value = serde_json::from_str(card)?;
    card["map_hash"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "the save's card names no map_hash".into())
}

pub(crate) fn run(options: Options) -> Result<()> {
    let card = options.save.with_extension("json");
    let package_hash =
        map_hash(&fs::read_to_string(&card).map_err(|error| {
            format!("no card beside the save at {} ({error})", card.display())
        })?)?;
    let (service, restored) = GameplayService::from_saved_replay(
        &options.save,
        &options.package_directory,
        aoe_server::Config::DEFAULT_SIM_HZ,
    )?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tick, list) = runtime.block_on(async {
        service.name_civilisations().await;
        service
            .inspect_scale_world(|world| (world.tick().0, world.stage_list()))
            .await
    });
    let stored = Stored {
        cut: None,
        ai_game: false,
        place: options.place,
        package_hash,
        commit: super::super::revision(),
        stage: options.stage.clone(),
        tick,
        list,
    };
    let directory = options.out.join(&stored.place);
    fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{}.json", options.stage));
    fs::write(&path, serde_json::to_vec(&stored)?)?;
    eprintln!(
        "benchmark-stage-from-save: {} of tick {tick} ({} players, {} buildings, {} units; the restore \
         lost {} units) written to {}. Play it with:\n  make game-score GAME_SCORE_ARGS=\"--scenario \
         stage-{} --map-hash {} --package-directory {} --stage-directory {}\"",
        stored.place,
        stored.list.players.len(),
        stored.list.buildings.len(),
        stored.list.units.len(),
        restored.units_lost,
        path.display(),
        stored.stage,
        stored.package_hash,
        options.package_directory.display(),
        directory.display()
    );
    Ok(())
}

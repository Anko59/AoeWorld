//! One headless game. The parent keeps the identification fields even if
//! this process cannot allocate enough memory to print its result.
use super::{BoxError, Game};
use aoe_server::{HeadlessMatch, HeadlessPlan};
use nix::sys::resource::{Resource, setrlimit};
use std::path::Path;

pub(crate) fn run(path: &Path) -> Result<(), BoxError> {
    let (nonce, game): (String, Game) = serde_json::from_reader(std::fs::File::open(path)?)?;
    let bytes = u64::from(game.memory_mib) << 20;
    setrlimit(Resource::RLIMIT_AS, bytes, bytes)?;
    #[cfg(test)]
    super::tests::inject(&game);
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build_global()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let line = match runtime.block_on(play(&game)) {
        Ok((hash, result)) => game.line(Some(hash), Some(result), None),
        Err(error) => game.failed(error.to_string()),
    };
    #[cfg(test)]
    let line = super::tests::alter(&game, line);
    println!("\n{nonce}{line}");
    #[cfg(test)]
    if game.fault == "bad_exit" {
        std::process::exit(1);
    }
    Ok(())
}

async fn play(game: &Game) -> Result<(String, serde_json::Value), BoxError> {
    let plan = HeadlessPlan {
        package_directory: game.packages.clone(),
        map_hash: HeadlessMatch::store_square_package(&game.packages, game.side_tiles, game.seed)?,
        seats: game.configs.len(),
        seed: game.seed,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let configs = game
        .configs
        .iter()
        .map(|raw| super::registry::parse(raw.get()))
        .collect::<Result<Vec<_>, _>>()?;
    let headless = HeadlessMatch::start_with_candidates(&plan, Some(&configs)).await?;
    let result = headless
        .play_to_result(
            game.ticks,
            game.sample_ticks,
            game.idle_minutes,
            game.max_decisions,
            std::time::Duration::from_millis(game.decision_ms),
        )
        .await?;
    #[cfg(test)]
    super::tests::check_strategy(game);
    Ok((plan.map_hash, serde_json::to_value(result)?))
}

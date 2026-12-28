//! Games started from a real game (#2316 task 7): `--save` (a save of the current format) or
//! `--stage-list` (a stored stage list, as `game-score` writes them), played whole or cut to
//! `--challenge`. Candidates sit on every other seat, the reference AI on the rest; `--rotate`
//! swaps the two halves. Map packages are read from `--packages`.
use super::{Batch, BoxError, Candidate, Line, Options, registry};
use aoe_ai::Config;
use aoe_server::HeadlessMatch;
use aoe_server::saved_start::SavedStart;
use std::fs;

async fn read(options: &Options) -> Result<SavedStart, BoxError> {
    if let Some(save) = &options.save {
        let hash = blake3::hash(&fs::read(save)?).to_hex().to_string();
        return Ok(SavedStart::from_save(save, &options.packages, hash).await?);
    }
    let path = options.stage_list.as_ref().ok_or("no start given")?;
    let bytes = fs::read(path)?;
    let stored: crate::game_score::stages::Stored = serde_json::from_slice(&bytes)?;
    Ok(SavedStart {
        name: stored.stage,
        source_hash: blake3::hash(&bytes).to_hex().to_string(),
        map_hash: stored.package_hash,
        list: stored.list,
    })
}

pub(super) async fn play(options: &Options) -> Result<Batch, BoxError> {
    let start = read(options).await?;
    let candidates: Vec<Config> = match &options.candidates {
        Some(path) => registry::parse(&fs::read(path)?)?,
        None => Vec::new(),
    };
    let mut batch = Batch::default();
    for game in 0..options.games {
        let seed = options.seed + u64::from(game);
        for flip in [false, true]
            .into_iter()
            .take(1 + usize::from(options.rotate))
        {
            let started = HeadlessMatch::start_saved(
                &start,
                options.challenge,
                &options.packages,
                seed,
                &candidates,
                flip,
            )
            .await?;
            let seats = started
                .configs
                .iter()
                .map(Candidate::new)
                .collect::<Result<Vec<_>, _>>()?;
            super::budgets::probe::begin(options.budgets.probing());
            let played = started
                .game
                .play_to_result(
                    options.ticks,
                    options.sample_ticks,
                    // The runner's defaults, as in the fresh-map path of mod.rs.
                    2,
                    1_000_000,
                    std::time::Duration::from_secs(1),
                )
                .await?;
            super::budgets::probe::end(options.budgets.probing(), options.ticks);
            let result = serde_json::to_value(played)?;
            batch
                .push(
                    Line {
                        game: batch.lines.len(),
                        candidates: &seats,
                        seed,
                        map_hash: &start.map_hash,
                        cut: None,
                        start: Some(&started.record),
                        seats: started.configs.len(),
                        cap_ticks: options.ticks,
                        unwatched: false,
                        programs: None,
                        result: &result,
                    },
                    &started.game,
                    &options.packages,
                    started.record.rectangle,
                )
                .await?;
        }
    }
    Ok(batch)
}

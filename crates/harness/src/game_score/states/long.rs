//! The long game: one match on the real map, every seat played by the Rust AI as the server plays
//! it, ticked as fast as the machine allows. At three moments it writes the game's own save
//! (`HeadlessMatch::save`), and every game minute it takes a census of the management layers, so
//! the summary can say what the Steward, the General and the Vassal did.
use super::describe::{self, Description};
use super::manifest::{Dropped, Entry, Game, Manifest, Minute, Moment};
use super::{Options, date, now, revision, variable};
use crate::game_score::BoxError;
use aoe_server::{HeadlessMatch, HeadlessPlan};
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// One line of the log every this many game minutes.
const LOG_EVERY: u64 = 5;

pub(super) fn minute_of(description: &Description, wall: Duration, hz: u64) -> Minute {
    Minute {
        game_minute: description.tick / (60 * hz.max(1)),
        wall_seconds: wall.as_secs(),
        units: description.units,
        seats_alive: description.seats_alive,
        stewards: description.stewards,
        generals: description.generals,
        vassals: description.vassals,
    }
}

/// Plays the long game of `options` on the package `hash` and writes the saves and the manifest
/// into `directory`. It stops at the wall-clock limit: the states it did not reach are listed as
/// dropped, with the reason.
pub(super) fn play(
    options: &Options,
    package: &Path,
    hash: &str,
    directory: &Path,
) -> Result<(), BoxError> {
    let workers = options.workers as usize;
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build_global()?;
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers.max(2))
        .enable_all()
        .build()?
        .block_on(game(options, package, hash, directory))
}

async fn game(
    options: &Options,
    package: &Path,
    hash: &str,
    directory: &Path,
) -> Result<(), BoxError> {
    let started = Instant::now();
    let limit = Duration::from_secs(60 * options.wall_minutes);
    let plan = HeadlessPlan {
        package_directory: package.to_owned(),
        map_hash: hash.to_owned(),
        seats: options.seats,
        seed: options.seed,
        late_game_percent: None,
        record_orders: false,
    };
    eprintln!(
        "game-states: {} seats on map {}, every seat the Rust AI, {workers} workers",
        options.seats,
        &hash[..8.min(hash.len())],
        workers = options.workers
    );
    let game = HeadlessMatch::start(&plan).await?;
    let hz = game
        .gameplay()
        .inspect_scale_world(|world| u64::from(world.config().tick_hz))
        .await;
    let targets = options.targets(hz)?;
    let seconds = now();
    let mut manifest = Manifest::new(
        hash,
        (
            &date(seconds),
            &variable("GITHUB_RUN_ID").unwrap_or_else(|| seconds.to_string()),
            &revision(),
        ),
        Game {
            seats: options.seats,
            seed: options.seed,
            workers: options.workers as usize,
            ..Game::default()
        },
    );
    let mut next = 0;
    let mut tick = 0;
    while next < targets.len() {
        game.tick().await;
        tick += 1;
        let at_minute = tick % (60 * hz) == 0;
        let moment = (tick == targets[next]).then(|| Moment::ALL[next]);
        if at_minute || moment.is_some() {
            let seats = options.seats;
            let seen = game
                .gameplay()
                .inspect_scale_world(|world| describe::of(world, seats))
                .await;
            if at_minute {
                manifest
                    .game
                    .timeline
                    .push(minute_of(&seen, started.elapsed(), hz));
                if (tick / (60 * hz)) % LOG_EVERY == 0 {
                    eprintln!(
                        "game-states: game minute {}, {:.0} wall s: {}",
                        tick / (60 * hz),
                        started.elapsed().as_secs_f64(),
                        seen.line("now", true)
                    );
                }
            }
            if let Some(moment) = moment {
                let saved = game.save(directory, moment.name()).await?;
                eprintln!(
                    "game-states: saved {} at tick {tick}: {} bytes",
                    saved.id, saved.bytes
                );
                manifest.entries.push(Entry {
                    moment,
                    id: saved.id,
                    bytes: saved.bytes,
                    description: seen,
                    check: None,
                });
                manifest.write(directory)?;
                next += 1;
            }
        }
        if tick % 100 == 0 && started.elapsed() > limit && next < targets.len() {
            let why = format!(
                "the wall-clock limit of {} minutes came at game minute {}",
                options.wall_minutes,
                tick / (60 * hz)
            );
            for moment in &Moment::ALL[next..] {
                manifest.dropped.push(Dropped {
                    moment: *moment,
                    why: "the long game did not reach it in time".to_owned(),
                });
            }
            manifest.game.stopped = Some(why);
            break;
        }
    }
    manifest.game.ticks_played = tick;
    manifest.game.wall_seconds = started.elapsed().as_secs();
    manifest.write(directory)?;
    eprintln!(
        "game-states: played {tick} ticks in {} s",
        manifest.game.wall_seconds
    );
    Ok(())
}

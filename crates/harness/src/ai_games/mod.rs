//! `make ai-games`: small headless games played by the Rust AI, one JSON line
//! per game with its result record (`HeadlessMatch::play_to_result`). The
//! record holds no timing or worker count, so the file is the same at any
//! worker count for the same seeds (#2316 task 1).
mod budgets;
mod cost;
mod cut;
mod pool;
mod programs;
mod record;
mod registry;
mod start;
#[cfg(test)]
mod tests;

use aoe_ai::{Candidate as _, Config, Reference};
use aoe_server::{HeadlessMatch, HeadlessPlan, MAX_MATCH_SLOTS};
use clap::Args;
use serde::Serialize;
use std::{fs, io::Write, path::PathBuf};

pub use programs::play_seat;

pub type BoxError = Box<dyn std::error::Error>;

/// Ticks of one game minute at the default simulation rate (10 per second).
const TICKS_PER_MINUTE: u64 = 60 * 10;

#[derive(Args, Debug, Clone)]
pub struct Options {
    /// Build the optional play server with the pinned league pool.
    #[arg(long)]
    build_pool: bool,
    /// Measure this registry candidate on the three fixed probes.
    #[arg(long)]
    cost: Option<String>,
    /// Replace the saved probe streams before measuring.
    #[arg(long, requires = "cost")]
    save_probes: bool,
    #[arg(long, default_value = ".cache/ai-games/probes")]
    probe_dir: PathBuf,
    #[arg(long, hide = true, requires = "cost")]
    replay_probe: Option<PathBuf>,
    /// Seeds to play, starting at --seed.
    #[arg(long, default_value_t = 2)]
    games: u32,
    /// JSON array of seat overrides, e.g. [{},{"code":"default","decision_hz":1}].
    #[arg(long)]
    candidates: Option<PathBuf>,
    /// JSON array with one seat program each: [{"command":["/bot"],"decision_hz":2}] (docs/ai-league.md).
    /// The seats then play without the built-in AI, and a program that fails only loses its seat.
    #[arg(long, conflicts_with_all = ["candidates", "corpus", "save", "stage_list", "rotate"])]
    programs: Option<PathBuf>,
    /// Longest wall time of one answer of a seat program, in seconds.
    #[arg(long, default_value_t = 5.0, requires = "programs")]
    answer_seconds: f64,
    /// No seat program makes a pact with another realm. Without it only seats of one family (`families` of
    /// their entries in --programs) are refused one.
    #[arg(long, requires = "programs")]
    no_pacts: bool,
    /// Imported civilisation catalogue (private game data): each seat plays one drawn from the seed.
    #[arg(long, requires = "programs")]
    civilisations: Option<PathBuf>,
    /// Study game with an explicit catalogue ID per seat in program order.
    #[arg(
        long,
        requires = "civilisations",
        conflicts_with = "record",
        value_delimiter = ','
    )]
    seat_civilisations: Vec<u16>,
    /// Print the SDK study trees for a private catalogue and exit.
    #[arg(long)]
    study_trees: Option<PathBuf>,
    /// Play the labelled corpus (`all`, or one entry by name): each entry in seat 0, today's AI
    /// in every other seat (#2409, `aoe_ai::corpus`).
    #[arg(long, conflicts_with_all = ["candidates", "save", "stage_list"])]
    corpus: Option<String>,
    /// Replay each seed with the candidate order reversed.
    #[arg(long)]
    rotate: bool,
    /// Source <hash>.json, alongside its pages directory.
    #[arg(long, requires = "cut", conflicts_with = "side_tiles")]
    source_package: Option<PathBuf>,
    /// Source tiles x,y,width,height or a world preset (river20, ffa50).
    #[arg(long, requires = "source_package")]
    cut: Option<cut::Selection>,
    /// Seats per game, all the Rust AI.
    #[arg(
        long,
        default_value_t = 2,
        default_value_if("cut", "river20", "20"),
        default_value_if("cut", "ffa50", "50")
    )]
    seats: usize,
    /// Side of the square map in tiles.
    #[arg(long, default_value_t = 128)]
    side_tiles: u32,
    /// Most ticks a game is played (default 12 game minutes).
    #[arg(long, default_value_t = 12 * TICKS_PER_MINUTE)]
    ticks: u64,
    /// Ticks between samples (default one game minute).
    #[arg(long, default_value_t = TICKS_PER_MINUTE)]
    sample_ticks: u64,
    /// Seed of the first game.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Rayon and runtime worker threads. Never changes the output.
    #[arg(long, default_value_t = 1)]
    workers: usize,
    /// Output file: one JSON line per game, in game order.
    #[arg(long, default_value = ".cache/ai-games/games.jsonl")]
    out: PathBuf,
    /// Record the game into this new folder, to watch it later (docs/spectator.md).
    #[arg(long, conflicts_with_all = ["save", "stage_list", "corpus", "rotate"])]
    record: Option<PathBuf>,
    /// Save the game every so many ticks into --save-to, each save named by its tick (docs/spectator.md).
    #[arg(long, requires = "save_to", conflicts_with_all = ["save", "stage_list", "corpus", "rotate"])]
    save_every: Option<u64>,
    /// Note the whole map every so many ticks into --save-to, for films of the game (docs/spectator.md).
    #[arg(long, requires = "save_to", conflicts_with_all = ["save", "stage_list", "corpus", "rotate"])]
    note_every: Option<u64>,
    /// Folder of --save-every and --note-every; with --record the same folder, to watch from there.
    #[arg(long)]
    save_to: Option<PathBuf>,
    /// Write every order, event and minute of the game to this file (docs/ai-league.md).
    #[arg(long, conflicts_with_all = ["save", "stage_list", "corpus", "rotate", "cost", "budgets"])]
    events: Option<PathBuf>,
    /// Play as if a person were in the game and looked at nothing: all land by the simpler rules of
    /// unwatched land, as most of it is in a real match. Without it every unit is played in full.
    #[arg(long, conflicts_with_all = ["record", "save", "stage_list", "corpus", "cost", "budgets"])]
    unwatched: bool,
    /// Write how the game stood at its end to this file, for `--from-end`; beside it goes
    /// `<file>.json` with the tick and the player of each seat left.
    #[arg(long, requires = "cut", conflicts_with_all = ["corpus", "rotate"])]
    save_end: Option<PathBuf>,
    /// Go on from the end of an earlier game (`--save-end`) on the same cut: --ticks more, with
    /// --seats the realms it left. A seat keeps its realm's civilisation, technologies and land.
    #[arg(long, requires_all = ["programs", "cut"], conflicts_with_all = ["civilisations", "record"])]
    from_end: Option<PathBuf>,
    /// Directory for the tiny map packages (and the map of --save or --stage-list).
    #[arg(long, default_value = ".cache/ai-games/packages")]
    packages: PathBuf,
    /// Start every game from this save (current format), on its map in --packages.
    #[arg(long, conflicts_with_all = ["stage_list", "source_package"])]
    save: Option<PathBuf>,
    /// Start every game from this stored stage list (as game-score writes them).
    #[arg(long, conflicts_with = "source_package")]
    stage_list: Option<PathBuf>,
    /// Cut the start to one challenge (battle, river, economy); omitted, the whole stage.
    #[arg(long)]
    challenge: Option<aoe_server::saved_start::Challenge>,
    /// `--budgets`: what one game of each start costs the machine (#2408).
    #[command(flatten)]
    budgets: budgets::Budgets,
}

/// Keep presentation data beside the result stream. Regrading and hashing the
/// same games must give the same answer with or without a local gazetteer.
#[derive(Debug, Default, PartialEq)]
struct Batch {
    lines: Vec<String>,
    places: Vec<Labels>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Labels {
    game: usize,
    realm_names: std::collections::BTreeMap<aoe_core::PlayerId, String>,
    provinces: Vec<aoe_map::ProvinceLabel>,
}

impl Batch {
    async fn push(
        &mut self,
        line: Line<'_>,
        game: &HeadlessMatch,
        directory: &std::path::Path,
        cut: Option<aoe_core::TileRect>,
    ) -> Result<(), BoxError> {
        self.lines.push(serde_json::to_string(&line)?);
        self.places.push(Labels {
            game: line.game,
            realm_names: game.realm_names(),
            provinces: game.province_labels(directory, cut).await,
        });
        Ok(())
    }
}

#[derive(Serialize)]
struct Line<'a> {
    game: usize,
    candidates: &'a [Candidate],
    seed: u64,
    map_hash: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<&'a cut::Cut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<&'a aoe_server::saved_start::StartRecord>,
    seats: usize,
    cap_ticks: u64,
    /// All land was played by the rules of unwatched land.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unwatched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    programs: Option<programs::Outcome>,
    result: &'a serde_json::Value,
}

#[derive(Serialize)]
struct Candidate {
    /// The config's name; absent for an unnamed (baseline) seat.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'static str>,
    hash: String,
    decision_hz: f64,
}

impl Candidate {
    fn new(config: &Config) -> Result<Self, BoxError> {
        config.validate_against_default()?;
        if config.decision_hz < 0.05 || !config.decision_hz.is_finite() {
            return Err("decision_hz must be finite and at least 0.05".into());
        }
        // Hash the full typed config in declaration order, independent of input key
        // order, whitespace and whether defaults were spelled out.
        let name = config.strategy.name();
        let code = (name != Reference.name()).then_some(name);
        let mut hash = blake3::Hasher::new();
        if let Some(name) = code {
            hash.update(registry::build_id()?.as_bytes());
            hash.update(name.as_bytes());
            hash.update(&[0]);
        }
        hash.update(&serde_json::to_vec(config)?);
        Ok(Self {
            name: (config.name != Config::default().name).then(|| config.name.clone()),
            code,
            hash: hash.finalize().to_hex().to_string(),
            decision_hz: config.decision_hz,
        })
    }
}

pub fn run(options: Options) -> Result<(), BoxError> {
    if options.build_pool {
        return pool::build();
    }
    if let Some(path) = &options.study_trees {
        let trees = aoe_server::civilisations::study_trees(path)?;
        println!("{}", serde_json::to_string(&trees)?);
        return Ok(());
    }
    if options.budgets.enabled() {
        return budgets::run(&options);
    }
    if let Some(name) = &options.cost {
        return cost::run(&options, name);
    }
    let saved = options.save.is_some() || options.stage_list.is_some();
    if options.games == 0 || (options.seats < 2 && !saved) {
        return Err("ai-games needs at least one game and two seats".into());
    }
    record::check(&options)?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(options.workers.max(1))
        .build_global()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(options.workers.max(2))
        .enable_all()
        .build()?;
    let Batch { lines, places } = runtime.block_on(play_all(&options))?;
    if let Some(parent) = options.out.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut beside = options.out.as_os_str().to_owned();
    beside.push(".places.jsonl");
    let mut labels = fs::File::create(PathBuf::from(beside))?;
    for game in places {
        serde_json::to_writer(&mut labels, &game)?;
        writeln!(labels)?;
    }
    let mut file = fs::File::create(&options.out)?;
    for line in &lines {
        writeln!(file, "{line}")?;
    }
    if let Some(path) = options.budgets.probe_path() {
        budgets::probe::write(path)?;
    }
    eprintln!(
        "ai-games: {} games written to {}",
        lines.len(),
        options.out.display()
    );
    Ok(())
}

async fn play_all(options: &Options) -> Result<Batch, BoxError> {
    if options.save.is_some() || options.stage_list.is_some() {
        return start::play(options).await;
    }
    if options.seats > MAX_MATCH_SLOTS {
        return Err(format!("ai-games supports at most {MAX_MATCH_SLOTS} seats").into());
    }
    let programs = options
        .programs
        .as_deref()
        .map(|path| programs::Seats::read(path, options.answer_seconds, !options.no_pacts))
        .transpose()?;
    let batches: Vec<Vec<Config>> = match (&options.corpus, &options.candidates) {
        _ if let Some(seats) = &programs => vec![seats.configs.clone()],
        (Some(which), _) => registry::corpus_seats(which, options.seats)?,
        (None, Some(path)) => vec![registry::parse(&fs::read(path)?)?],
        (None, None) => vec![vec![Config::default(); options.seats]],
    };
    if batches.iter().any(|configs| configs.len() != options.seats) {
        return Err("expected one candidate per seat".into());
    }
    let mut cut = cut::Cut::resolve(options)?;
    let directory = if let Some(path) = &options.source_package {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."))
            .to_owned()
    } else {
        fs::create_dir_all(&options.packages)?;
        options.packages.clone()
    };
    let mut batch = Batch::default();
    for mut configs in batches {
        let mut candidates = configs
            .iter()
            .map(Candidate::new)
            .collect::<Result<Vec<_>, _>>()?;
        for game in 0..options.games {
            let seed = options.seed + u64::from(game);
            let map_hash = match &cut {
                Some(cut) => cut.source_map_hash.clone(),
                None => HeadlessMatch::store_square_package(&directory, options.side_tiles, seed)?,
            };
            let plan = HeadlessPlan {
                package_directory: directory.clone(),
                map_hash: map_hash.clone(),
                seats: options.seats,
                seed,
                late_game_percent: None,
                record_orders: false,
                human: false,
            };
            for _ in 0..=u8::from(options.rotate) {
                let region = cut.as_ref().map(|c| c.rectangle);
                let headless = record::start(options, &plan, &configs, region).await?;
                if batch.lines.is_empty()
                    && let Some(cut) = &mut cut
                {
                    (cut.river_tiles, cut.relief) =
                        headless.gameplay().inspect_scale_world(cut::ground).await?;
                    if matches!(options.cut, Some(cut::Selection::River20)) && cut.river_tiles == 0
                    {
                        return Err("river20 contains no river on this source".into());
                    }
                }
                if options.unwatched {
                    headless.gameplay().play_unwatched().await;
                }
                if let Some(seats) = &programs {
                    headless.run_seat_programs(&seats.programs).await?;
                }
                if let Some(path) = &options.events {
                    headless.log_events(path).await?;
                }
                if let (Some(ticks), Some(folder)) = (options.save_every, &options.save_to) {
                    headless.save_every(ticks, folder).await?;
                }
                if let (Some(ticks), Some(folder)) = (options.note_every, &options.save_to) {
                    headless.note_every(ticks, folder).await?;
                }
                budgets::probe::begin(options.budgets.probing());
                let (from, _) = headless.seats_now().await;
                let played = headless
                    .play_to_result(
                        from + options.ticks,
                        options.sample_ticks,
                        // The runner's defaults; the per-process runner (#2351) makes them options.
                        2,
                        1_000_000,
                        std::time::Duration::from_secs(1),
                    )
                    .await?;
                budgets::probe::end(options.budgets.probing(), options.ticks);
                headless.finish_events().await?;
                let recorded = headless.gameplay().finish_recording().await;
                recorded.map_err(|error| error.to_string())?;
                if let Some(path) = &options.save_end {
                    record::save_end(&headless, path).await?;
                }
                let result = serde_json::to_value(played)?;
                let programs = match &programs {
                    Some(_) => Some(programs::Outcome::read(&headless).await?),
                    None => None,
                };
                batch
                    .push(
                        Line {
                            game: batch.lines.len(),
                            candidates: &candidates,
                            seed,
                            map_hash: &map_hash,
                            cut: cut.as_ref(),
                            start: None,
                            seats: options.seats,
                            cap_ticks: options.ticks,
                            unwatched: options.unwatched,
                            programs,
                            result: &result,
                        },
                        &headless,
                        &directory,
                        region,
                    )
                    .await?;
                if options.rotate {
                    configs.reverse();
                    candidates.reverse();
                }
            }
        }
    }
    Ok(batch)
}

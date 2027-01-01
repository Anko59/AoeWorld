//! `make benchmark-pool`: make every place's map, check its start, write `gates/benchmark/pool.json`.
//!
//! A good start is one where the benchmark game can be played and is worth playing:
//! - every one of the seats gets a village on the main land, exactly as `POST /match` places them;
//! - there are at least `MIN_NECKS` necks an army has to file through (fords, passes, bridges),
//!   where the pull requests of step 6 measure traffic.
use super::{Locations, POOL, Pool, Pooled, Result};
use crate::game_map;
use crate::game_score::choke::{MapGround, necks};
use aoe_map::{GENERATION_RECIPE_VERSION, MAP_SCHEMA_VERSION};
use aoe_server::{HeadlessMatch, HeadlessPlan};
use clap::Args;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Seats of the benchmark game: 99 AI players and the simulated person.
const SEATS: usize = 100;
/// Necks a map needs: fewer and armies never have to queue anywhere.
const MIN_NECKS: usize = 2;

#[derive(Args, Debug, Clone)]
pub(crate) struct Options {
    /// The geodata source cache.
    #[arg(long, env = "AOE_GEODATA_CACHE", default_value = ".cache/geodata")]
    pub(crate) cache: PathBuf,
    /// The package directory; omitted, the shared home's (as `make game-map`).
    #[arg(long, env = "AOE_MAP_PACKAGE")]
    pub(crate) packages: Option<PathBuf>,
    /// The release `aoe-map-worker` executable.
    #[arg(long, default_value = "target/release/aoe-map-worker")]
    pub(crate) worker: PathBuf,
    /// Only these places (ids of the locations file); the others keep their pool entry.
    #[arg(long = "place")]
    pub(crate) only: Vec<String>,
}

/// A directory that holds the package `hash` of `packages` alone, as links: a match loads every
/// package of its directory and refuses one an older generator made, which the shared directory
/// may keep.
fn alone(packages: &Path, hash: &str) -> std::io::Result<PathBuf> {
    let directory = packages.join("linked").join(hash);
    fs::create_dir_all(directory.join("pages"))?;
    let manifest = directory.join(format!("{hash}.json"));
    if !manifest.exists() {
        // A hard link: the map store reads only a regular file.
        fs::hard_link(packages.join(format!("{hash}.json")), &manifest)?;
    }
    let pages = directory.join("pages").join(hash);
    if !pages.exists() {
        link_tree(&packages.join("pages").join(hash), &pages)?;
    }
    Ok(directory)
}

/// `to` as real directories whose files are hard links to those of `from`: the map store refuses
/// a symbolic link anywhere in a package.
fn link_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            link_tree(&entry.path(), &target)?;
        } else {
            fs::hard_link(entry.path(), target)?;
        }
    }
    Ok(())
}

/// What the start of `hash` gives, as (good, villages, necks, why not).
fn good_start(packages: &Path, hash: &str) -> (bool, usize, usize, String) {
    let directory = match alone(packages, hash) {
        Ok(directory) => directory,
        Err(error) => return (false, 0, 0, error.to_string()),
    };
    let directory = directory.as_path();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => return (false, 0, 0, error.to_string()),
    };
    let started = runtime.block_on(HeadlessMatch::start(&HeadlessPlan {
        package_directory: directory.to_owned(),
        map_hash: hash.to_owned(),
        seats: SEATS,
        seed: 1,
        late_game_percent: None,
        record_orders: false,
        // The start alone is checked: nobody needs to watch it.
        human: false,
        civilisations: None,
    }));
    let villages = match started {
        Ok(_) => SEATS,
        Err(error) => return (false, 0, 0, format!("the villages do not fit: {error}")),
    };
    let necks = match runtime.block_on(HeadlessMatch::bare_world(directory, hash)) {
        Ok(world) => MapGround::of(&world).map_or(0, |ground| necks(&ground)),
        Err(error) => return (false, villages, 0, error.to_string()),
    };
    if necks < MIN_NECKS {
        return (
            false,
            villages,
            necks,
            format!("{necks} necks, fewer than {MIN_NECKS}"),
        );
    }
    (true, villages, necks, String::new())
}

pub(super) fn pool_for_refresh(root: &Path, partial: bool) -> Result<Pool> {
    let mut pool = if root.join(POOL).try_exists()? {
        Pool::read(root)?
    } else {
        Pool {
            doc: String::new(),
            schema_version: MAP_SCHEMA_VERSION,
            generation_recipe_version: GENERATION_RECIPE_VERSION,
            places: Vec::new(),
        }
    };
    if (pool.schema_version, pool.generation_recipe_version)
        != (MAP_SCHEMA_VERSION, GENERATION_RECIPE_VERSION)
    {
        if partial {
            return Err("Cannot refresh --place across map schemas or recipes. Keep the existing pool or rebuild all places together.".into());
        }
        pool.places.clear();
    }
    Ok(pool)
}

pub(crate) fn run(options: Options) -> Result<()> {
    let root = std::env::current_dir()?;
    let locations = Locations::read(&root)?;
    let mut pool = pool_for_refresh(&root, !options.only.is_empty())?;
    let packages = options
        .packages
        .clone()
        .unwrap_or_else(crate::game_score::pr::home::default_packages);
    let requests = packages.join("requests");
    fs::create_dir_all(&requests)?;
    pool.doc = format!(
        "Written by `make benchmark-pool` from {}: one map per place, its start checked. Recipe: docs/scale/benchmark-locations.md.",
        super::LOCATIONS
    );
    pool.schema_version = MAP_SCHEMA_VERSION;
    pool.generation_recipe_version = GENERATION_RECIPE_VERSION;
    for place in &locations.places {
        if !options.only.is_empty() && !options.only.contains(&place.id) {
            continue;
        }
        let request = requests.join(format!("{}.json", place.id));
        fs::write(&request, serde_json::to_vec(&locations.request(place))?)?;
        eprintln!("benchmark-pool: {} ({})", place.id, place.name);
        let map = game_map::Options {
            request,
            cache: options.cache.clone(),
            packages: Some(packages.clone()),
            worker: options.worker.clone(),
            attempts: 3,
            retry_wait_seconds: 30,
            no_fetch: false,
            soft: false,
        };
        let entry = match game_map::ensure(&map)? {
            game_map::Outcome::Ready(ready) => {
                let (good, villages, necks, why) = good_start(&packages, &ready.hash);
                Pooled {
                    id: place.id.clone(),
                    package_hash: ready.hash,
                    good,
                    villages,
                    necks,
                    why,
                }
            }
            game_map::Outcome::Unavailable(why) => Pooled {
                id: place.id.clone(),
                package_hash: String::new(),
                good: false,
                villages: 0,
                necks: 0,
                why,
            },
        };
        eprintln!(
            "benchmark-pool: {} good={} villages={} necks={} {}",
            entry.id, entry.good, entry.villages, entry.necks, entry.why
        );
        pool.places.retain(|pooled| pooled.id != entry.id);
        pool.places.push(entry);
        // Written after every place: a long run that stops keeps what it made.
        let order = |id: &str| locations.places.iter().position(|p| p.id == id);
        pool.places.sort_by_key(|pooled| order(&pooled.id));
        fs::write(root.join(POOL), serde_json::to_string_pretty(&pool)? + "\n")?;
    }
    Ok(())
}

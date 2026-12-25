use super::{
    MatchError, MatchRules, fresh_seed, place_villages, rules, seats, valid_slot_count, warmup,
};
use crate::{AppState, Config, GameplayService, gameplay::SlotSetup, map_store};
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_map::{EnvironmentPageProvider, MapPackage};
use aoe_simulation::{GameWorld, GameWorldError};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicUsize},
};

pub(super) struct MatchPaths {
    pub(super) packages: Option<PathBuf>,
    geodata: PathBuf,
}

impl MatchPaths {
    pub(super) fn from_state(state: &AppState) -> Self {
        Self {
            packages: state.map_package_directory.clone(),
            geodata: state.geodata_cache_directory.clone(),
        }
    }

    #[cfg(test)]
    pub(super) fn local(packages: PathBuf, geodata: PathBuf) -> Self {
        Self {
            packages: Some(packages),
            geodata,
        }
    }
}

impl Default for MatchPaths {
    fn default() -> Self {
        Self {
            packages: None,
            geodata: PathBuf::from(Config::DEFAULT_GEODATA_CACHE_DIRECTORY),
        }
    }
}

/// The empty world of a map, or of a rectangle of it in the map's own tiles,
/// with its provinces and its navigation.
pub(super) fn ground(
    package: MapPackage,
    provider: Option<Arc<dyn EnvironmentPageProvider>>,
    cut: Option<TileRect>,
    directory: Option<&Path>,
    cancelled: &dyn Fn() -> bool,
) -> Result<GameWorld, MatchError> {
    let content_hash = package.content_hash;
    let side = package.estimate.tiles_per_side as i32;
    if let Some(rect) = cut {
        let mut world = GameWorld::from_map_cut(package, provider, rect)?;
        if let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() {
            let directory = directory
                .ok_or_else(|| MatchError::Navigation("missing source directory".into()))?;
            let atlas = map_store::provinces::read_atlas(directory, content_hash, side)
                .map_err(MatchError::Navigation)?;
            let local = atlas
                .clip(rect, generator, cancelled)
                .map_err(GameWorldError::Environment)?;
            // A temporary snapshot must never replace the source package's navigation.
            map_store::navigation::prepare(generator, content_hash, None, cancelled)
                .map_err(MatchError::Navigation)?;
            world.install_provinces(local);
        }
        return Ok(world);
    }
    let mut world = match provider {
        Some(provider) => GameWorld::from_page_provider(package, provider)?,
        None if package.environment.samples_per_axis == 0 => GameWorld::from_map(package)?,
        None => return Err(GameWorldError::InvalidTerrain.into()),
    };
    map_store::provinces::install(&mut world, content_hash, directory)
        .map_err(MatchError::Navigation)?;
    map_store::navigation::prepare_world(&world, content_hash, directory, cancelled)
        .map_err(MatchError::Navigation)?;
    Ok(world)
}

impl GameplayService {
    /// A match on `package`: `humans[i]` says whether slot `i` is a person
    /// (claimable by a plain Hello) or an AI process (token only). Player ids
    /// are the slot indices, and the villages are spread over the whole map.
    pub fn from_match(
        package: MapPackage,
        provider: Option<Arc<dyn EnvironmentPageProvider>>,
        humans: &[bool],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, MatchError> {
        // A fresh seed every match: the seeded shuffle deals the human
        // (slot 0) any seat's ideal, never always the first/canonical one
        // (#2170). Deterministic layouts remain available via with_seed.
        let rules = MatchRules::default().with_seed(fresh_seed());
        Self::from_match_rules(
            package,
            provider,
            humans,
            &rules,
            &AtomicUsize::new(0),
            cancelled,
        )
        .map(|(service, _)| service)
    }

    /// `from_match` under `rules`: extra start units for every seat and
    /// independent per-seat world storage budgets.
    /// Also returns how many start units were placed; `placed` counts the
    /// villages settled so far (a loading screen's progress).
    pub fn from_match_rules(
        package: MapPackage,
        provider: Option<Arc<dyn EnvironmentPageProvider>>,
        humans: &[bool],
        rules: &MatchRules,
        placed: &AtomicUsize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Self, u64), MatchError> {
        Self::from_match_rules_stored(
            package,
            provider,
            humans,
            rules,
            placed,
            cancelled,
            &MatchPaths::default(),
        )
    }

    pub(super) fn from_match_rules_stored(
        package: MapPackage,
        provider: Option<Arc<dyn EnvironmentPageProvider>>,
        humans: &[bool],
        rules: &MatchRules,
        placed: &AtomicUsize,
        cancelled: &dyn Fn() -> bool,
        paths: &MatchPaths,
    ) -> Result<(Self, u64), MatchError> {
        if !valid_slot_count(humans.len()) {
            return Err(MatchError::SlotCount);
        }
        // Before the civilisations are shared out over the tiles.
        if (rules.start_tiles.as_ref()).is_some_and(|tiles| tiles.len() != humans.len()) {
            return Err(MatchError::SlotCount);
        }
        let directory = paths.packages.as_deref();
        let (request, estimate) = (package.request, package.estimate);
        let content_hash = package.content_hash;
        let content_hash_hex = package.content_hash_hex();
        let metadata = crate::gameplay_map::map_metadata(&package);
        let mut world = ground(package, provider, rules.cut, directory, cancelled)?;
        world.set_tick_hz(crate::Config::sim_hz_from_env());
        let navigation_started = std::time::Instant::now();
        world
            .prepare_navigation(cancelled)
            .map_err(GameWorldError::Environment)?;
        tracing::info!(
            elapsed_ms = navigation_started.elapsed().as_millis() as u64,
            "map navigation prepared"
        );
        world.set_limits(rules.limits(humans.len()));
        if let Some(list) = &rules.stage {
            return super::headless::stage::lay_on_world(
                world,
                list,
                rules.seed.unwrap_or(0),
                humans,
                content_hash,
            );
        }
        // A seat's civilisation is its choice, or that of a homeland near the
        // place meant for it: installed at its Town Center, before any unit.
        let map = seats::cities::MapCoordinates::new(request, estimate);
        let origin = rules.cut.map_or(TileCoord::new(0, 0), |rect| rect.min);
        let plan = match &rules.start_tiles {
            Some(_) => None,
            None => Some(seats::Plan::new(
                &world,
                humans.len(),
                rules.seed,
                cancelled,
            )?),
        };
        let meant = match (&plan, &rules.start_tiles) {
            (Some(plan), _) => &plan.ideals,
            (None, Some(tiles)) => tiles,
            (None, None) => return Err(MatchError::NoStart(0)),
        };
        let places: Vec<_> = meant
            .iter()
            .map(|tile| map.location(f64::from(tile.x + origin.x), f64::from(tile.y + origin.y)))
            .collect();
        let civilisations = rules.civilisations.shared_out(&places);
        let mut install =
            |world: &mut GameWorld, player: PlayerId, _: TileCoord| -> Result<(), MatchError> {
                if world.civilisation_rules(player).is_none()
                    && let Some(civilisation) = civilisations
                        .get(usize::from(player.0))
                        .and_then(Option::as_ref)
                {
                    world.set_civilisation_rules(player, civilisation.clone())?;
                }
                Ok(())
            };
        let starts = match &plan {
            None => seats::place_explicit(
                &mut world,
                humans.len(),
                meant,
                placed,
                cancelled,
                &mut install,
            )?,
            Some(plan) => place_villages(&mut world, plan, placed, cancelled, &mut install)?,
        };
        let names = seats::cities::names(&world, request, estimate, humans, &paths.geodata, origin);
        let terrain = warmup::camera(&world, &starts, humans, &content_hash_hex, cancelled)?;
        warmup::prepare(&world, &starts, cancelled)?;
        let seeded = rules::seed_units(&mut world, &starts, rules, cancelled)?;
        world.place_relics(&starts, cancelled)?;
        rules.configure_relic_victory(&mut world, humans)?;
        world
            .prepare_navigation(cancelled)
            .map_err(GameWorldError::Environment)?;
        let setups = starts
            .into_iter()
            .zip(humans)
            .enumerate()
            .map(|(index, (primary_unit_id, human))| SlotSetup {
                player: PlayerId(index as u16),
                primary_unit_id,
                human: *human,
            })
            .collect();
        let service =
            Self::from_named_world_slots(world, setups, Some(content_hash), Some(metadata), names);
        service.install_initial_terrain(terrain);
        Ok((service, seeded))
    }
}

#[cfg(test)]
mod tests;

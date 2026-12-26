use super::request_cancellation;
use crate::{AppState, GameplayService, map_store, terrain_cache};
use aoe_core::TileRect;
use aoe_map::{
    CompactChunk, EnvironmentPageError, EnvironmentPageProvider, LandscapeChunk, MapChunkGenerator,
    MapPackage,
};
use aoe_sdk::TerrainObservation;
use axum::http::StatusCode;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{Mutex, RwLock};

/// The map data needed by clients fetching chunks. It does not own the active
/// match or the server, so a client can use it without keeping either alive.
#[derive(Clone)]
struct ChunkSource {
    cache: Arc<Mutex<terrain_cache::TerrainCache>>,
    packages: Arc<RwLock<BTreeMap<String, MapPackage>>>,
    providers: Arc<RwLock<crate::page_residency::Registry>>,
    directory: Option<PathBuf>,
}

/// Each background or HTTP chunk job repeatedly samples the same source
/// pages. Keep the bounded worker memo only for this job, so hot samples
/// need no shared residency lock and later jobs still verify reloaded pages.
pub(super) fn landscape_worker(
    package: &MapPackage,
    provider: Arc<dyn EnvironmentPageProvider>,
) -> Result<MapChunkGenerator, StatusCode> {
    let source = package
        .generator_with_page_provider(provider)
        .map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(source.navigation_preparation_worker())
}

/// The terrain of `part` of a map in its own tiles, or of the whole map.
pub(super) fn part_of(
    generator: MapChunkGenerator,
    part: Option<TileRect>,
) -> Result<MapChunkGenerator, EnvironmentPageError> {
    part.map_or(Ok(generator.clone()), |rect| generator.cut(rect))
}

/// The generator that answers for the ground of a game: the package's own, over
/// its source pages where it has some, or the recorded `part` of it.
pub(super) fn ground_generator(
    package: &MapPackage,
    provider: Option<Arc<map_store::PageResidency>>,
    part: Option<TileRect>,
) -> Result<MapChunkGenerator, StatusCode> {
    let generator = match provider {
        Some(provider) => landscape_worker(package, provider)?,
        None => package.generator(),
    };
    part_of(generator, part).map_err(|_| StatusCode::NOT_FOUND)
}

/// What the caches keep `part` of map `hash` under.
pub(super) fn part_key(hash: &str, part: Option<TileRect>) -> String {
    part.map_or_else(
        || hash.to_owned(),
        |TileRect { min, max }| format!("{hash}:{},{}-{},{}", min.x, min.y, max.x, max.y),
    )
}

/// How long a browser may keep an answer about the ground of `part`. The address
/// names the whole map, so what it says of a part holds for this game only.
pub(super) const fn browser_keeps(part: Option<TileRect>) -> &'static str {
    match part {
        Some(_) => "no-store",
        None => "public, max-age=86400, immutable",
    }
}

impl ChunkSource {
    fn new(state: &AppState) -> Self {
        Self {
            cache: state.terrain_cache.clone(),
            packages: state.map_packages.clone(),
            providers: state.page_residencies.clone(),
            directory: state.map_package_directory.clone(),
        }
    }

    async fn load(
        &self,
        game: &GameplayService,
        key: terrain_cache::Key,
        human: bool,
    ) -> Result<CompactChunk, StatusCode> {
        let package = self.packages.read().await.get(&key.content_hash).cloned();
        let part = package.and_then(|package| game.recorded_part(&package.content_hash));
        let kept = terrain_cache::Key {
            content_hash: part_key(&key.content_hash, part),
            ..key
        };
        let cached = self.cache.lock().await.lookup(&kept);
        if let Some(chunk) = cached.and_then(terrain_cache::Payload::expand) {
            return Ok(chunk);
        }
        if let Some(chunk) = game.initial_terrain_chunk(&key) {
            return Ok(chunk);
        }
        let (chunk, stored) = self
            .prepare(game, &key, Some(human), |scene| {
                let chunk =
                    CompactChunk::encode(scene).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                let stored = terrain_cache::Payload::new(chunk.clone());
                Ok((chunk, stored))
            })
            .await?;
        self.cache.lock().await.store(kept, stored);
        Ok(chunk)
    }

    /// `human` is the HTTP lane. Native seats queue in the background lane.
    async fn prepare<T: Send + 'static>(
        &self,
        game: &GameplayService,
        key: &terrain_cache::Key,
        human: Option<bool>,
        project: impl FnOnce(&LandscapeChunk) -> Result<T, StatusCode> + Send + 'static,
    ) -> Result<T, StatusCode> {
        let package = self
            .packages
            .read()
            .await
            .get(&key.content_hash)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)?;
        let chunks =
            i32::try_from(package.chunk_count_per_side()).map_err(|_| StatusCode::NOT_FOUND)?;
        let (x, y) = (key.x, key.y);
        if x < 0 || y < 0 || x >= chunks || y >= chunks {
            return Err(StatusCode::NOT_FOUND);
        }
        let (_cancellation_guard, cancelled) = request_cancellation();
        let provider = self
            .residency(&package, cancelled.clone())
            .await
            .map_err(|_| StatusCode::NOT_FOUND)?;
        let part = game.recorded_part(&package.content_hash);
        let work = move || {
            let generator = ground_generator(&package, provider, part)?;
            let scene = generator
                .landscape_chunk_with_cancel(x, y, &|| cancelled.load(Ordering::Acquire))
                .map_err(|_| StatusCode::NOT_FOUND)?;
            project(&scene)
        };
        let prepared = match human {
            Some(human) => game.prepare_terrain(human, work).await,
            None => game.prepare_terrain_queued(work).await,
        };
        prepared.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    }

    async fn residency(
        &self,
        package: &MapPackage,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Option<Arc<map_store::PageResidency>>, (StatusCode, String)> {
        if package.environment.samples_per_axis == 0 {
            return Ok(None);
        }
        let hash = package.content_hash_hex();
        let mut providers = self.providers.write().await;
        if let Some(provider) = providers.get(&hash) {
            return Ok(Some(provider));
        }
        let directory = self.directory.clone().ok_or((
            StatusCode::SERVICE_UNAVAILABLE,
            "prepared map package storage is not configured".to_owned(),
        ))?;
        let package_copy = package.clone();
        let provider = tokio::task::spawn_blocking(move || {
            map_store::PageResidency::open(&directory, &package_copy, &|| {
                cancelled.load(Ordering::Acquire)
            })
            .map_err(|error| error.to_string())
        })
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "map page index task failed".to_owned(),
            )
        })?
        .map_err(|error| (StatusCode::NOT_FOUND, error))?;
        providers.insert(hash, provider.clone());
        Ok(Some(provider))
    }
}

/// One copy of the public terrain observed by the native seats of a match.
/// The seats share its ground with their SDK catalogs and drop it with the match.
#[derive(Clone)]
pub(crate) struct SeatTerrain {
    source: ChunkSource,
    navigation: Option<([u8; 32], aoe_map::NavigationTarget)>,
    bytes: Arc<std::sync::atomic::AtomicUsize>,
    observed: Arc<Mutex<BTreeMap<terrain_cache::Key, Arc<TerrainObservation>>>>,
}

impl SeatTerrain {
    pub(crate) async fn new(state: &AppState, game: &GameplayService) -> Self {
        // Take one weak handle at seating. Requests need no world lock and
        // can pick up a bake that finishes after the first observation.
        let navigation = match (game.map_hash(), game.world.read().await.terrain()) {
            (Some(hash), aoe_simulation::Terrain::Map { generator, .. }) => {
                Some((hash, generator.navigation_target()))
            }
            _ => None,
        };
        Self {
            bytes: game.ai_seats.terrain_counter(),
            source: ChunkSource::new(state),
            navigation,
            observed: Arc::default(),
        }
    }

    /// Only the immutable package data, never the match's resource overlay.
    async fn snapshot(&self, key: &terrain_cache::Key) -> Option<Arc<aoe_map::NavigationSnapshot>> {
        let (hash, navigation) = self.navigation.as_ref()?;
        let packages = self.source.packages.read().await;
        if packages.get(&key.content_hash)?.content_hash != *hash {
            return None;
        }
        navigation.snapshot()
    }

    pub(crate) async fn queued(
        &self,
        game: &GameplayService,
        key: terrain_cache::Key,
    ) -> Result<Arc<TerrainObservation>, StatusCode> {
        if let Some(chunk) = self.observed.lock().await.get(&key).cloned() {
            return Ok(chunk);
        }
        let chunk = if let Some(snapshot) = self.snapshot(&key).await {
            let coordinates = (key.x, key.y);
            game.prepare_terrain_queued(move || {
                TerrainObservation::from_snapshot(&snapshot, coordinates)
            })
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
            .ok_or(StatusCode::NOT_FOUND)?
        } else {
            self.source
                .prepare(game, &key, None, |scene| {
                    Ok(TerrainObservation::from_landscape(scene))
                })
                .await?
        };
        let mut observed = self.observed.lock().await;
        Ok(observed
            .entry(key)
            .or_insert_with_key(|key| {
                let bytes = chunk.storage_bytes()
                    + size_of::<terrain_cache::Key>()
                    + key.content_hash.capacity()
                    + size_of::<Arc<TerrainObservation>>()
                    + 2 * size_of::<usize>();
                self.bytes.fetch_add(bytes, Ordering::Relaxed);
                Arc::new(chunk)
            })
            .clone())
    }
}

pub(crate) async fn terrain_chunk(
    state: &AppState,
    key: terrain_cache::Key,
    human: bool,
) -> Result<CompactChunk, StatusCode> {
    let game = state.gameplay.read().await.clone();
    ChunkSource::new(state).load(&game, key, human).await
}

pub(crate) async fn page_residency(
    state: &AppState,
    package: &MapPackage,
    cancelled: Arc<AtomicBool>,
) -> Result<Option<Arc<map_store::PageResidency>>, (StatusCode, String)> {
    ChunkSource::new(state).residency(package, cancelled).await
}

use super::request_cancellation;
use crate::{AppState, GameplayService, map_store, terrain_cache};
use aoe_map::{CompactChunk, MapPackage};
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
pub(crate) struct ChunkSource {
    cache: Arc<Mutex<terrain_cache::TerrainCache>>,
    packages: Arc<RwLock<BTreeMap<String, MapPackage>>>,
    providers: Arc<RwLock<crate::page_residency::Registry>>,
    directory: Option<PathBuf>,
}

impl ChunkSource {
    pub(crate) fn new(state: &AppState) -> Self {
        Self {
            cache: state.terrain_cache.clone(),
            packages: state.map_packages.clone(),
            providers: state.page_residencies.clone(),
            directory: state.map_package_directory.clone(),
        }
    }

    /// The same chunk as the HTTP route, with queued background admission.
    pub(crate) async fn queued(
        &self,
        game: &GameplayService,
        key: terrain_cache::Key,
    ) -> Result<CompactChunk, StatusCode> {
        self.load(game, key, None).await
    }

    /// `human` is the route's lane; `None` queues in the background lane.
    async fn load(
        &self,
        game: &GameplayService,
        key: terrain_cache::Key,
        human: Option<bool>,
    ) -> Result<CompactChunk, StatusCode> {
        if let Some(chunk) = self.cache.lock().await.get(&key) {
            return Ok(chunk);
        }
        if let Some(chunk) = game.initial_terrain_chunk(&key) {
            return Ok(chunk);
        }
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
        let work = move || -> Result<CompactChunk, StatusCode> {
            let generator = if let Some(provider) = provider {
                package
                    .generator_with_page_provider(provider)
                    .map_err(|_| StatusCode::NOT_FOUND)?
            } else {
                package.generator()
            };
            let scene = generator
                .landscape_chunk_with_cancel(x, y, &|| cancelled.load(Ordering::Acquire))
                .map_err(|_| StatusCode::NOT_FOUND)?;
            CompactChunk::encode(&scene).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        };
        let prepared = match human {
            Some(human) => game.prepare_terrain(human, work).await,
            None => game.prepare_terrain_queued(work).await,
        };
        let chunk = prepared.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;
        self.cache.lock().await.insert(key, chunk.clone());
        Ok(chunk)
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

pub(crate) async fn terrain_chunk(
    state: &AppState,
    key: terrain_cache::Key,
    human: bool,
) -> Result<CompactChunk, StatusCode> {
    let game = state.gameplay.read().await.clone();
    ChunkSource::new(state).load(&game, key, Some(human)).await
}

pub(crate) async fn page_residency(
    state: &AppState,
    package: &MapPackage,
    cancelled: Arc<AtomicBool>,
) -> Result<Option<Arc<map_store::PageResidency>>, (StatusCode, String)> {
    ChunkSource::new(state).residency(package, cancelled).await
}

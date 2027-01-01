//! Map-only wildlife journal. Stock changes checkpoint independently of terrain
//! harvests: at most once a game minute, written away from the tick.
use super::{ResourceLifecycleError, persistence_succeeded, store};
use aoe_simulation::{GameWorld, MapHerdSnapshot};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Deserialize, Serialize)]
struct Checkpoint {
    map_content_hash: [u8; 32],
    generation: u64,
    tick: u64,
    stock: MapHerdSnapshot,
}

#[derive(Default)]
struct Written {
    generation: u64,
    live_revision: u64,
    retry: bool,
    writing: bool,
}

pub(super) struct HerdPersistence {
    directory: PathBuf,
    hash: [u8; 32],
    byte_limit: u64,
    clock_origin: u64,
    written: Arc<Mutex<Written>>,
}

impl HerdPersistence {
    pub(super) fn open(
        overlays: &Path,
        hash: [u8; 32],
        world: &mut GameWorld,
    ) -> Result<Self, ResourceLifecycleError> {
        let directory = overlays.join("herds");
        // Far above every animal and square of land of the largest map.
        let byte_limit = 1 << 28;
        let checkpoint = load(&directory, hash, byte_limit)?;
        let mut written = Written::default();
        let mut clock_origin = 0;
        if let Some(checkpoint) = checkpoint {
            clock_origin = checkpoint.tick;
            written.generation = checkpoint.generation;
            world.restore_map_herds(checkpoint.stock)?;
        }
        written.live_revision = world.wildlife_revision();
        Ok(Self {
            directory,
            hash,
            byte_limit,
            clock_origin,
            written: Arc::new(Mutex::new(written)),
        })
    }

    /// Called under the world guard: copies the numbers and hands them to a
    /// writer thread.
    pub(super) fn step(&self, world: &GameWorld) {
        let minute = 60 * u64::from(world.config().tick_hz);
        if !world.tick().0.is_multiple_of(minute) {
            return;
        }
        let Ok(mut written) = self.written.lock() else {
            persistence_succeeded(Err(ResourceLifecycleError::Task));
            return;
        };
        let revision = world.wildlife_revision();
        if written.writing || (!written.retry && revision == written.live_revision) {
            return;
        }
        let Some(generation) = written.generation.checked_add(1) else {
            persistence_succeeded(Err(ResourceLifecycleError::StaleRevision));
            return;
        };
        let checkpoint = Checkpoint {
            map_content_hash: self.hash,
            generation,
            tick: self.clock_origin.saturating_add(world.tick().0),
            stock: world.map_herd_snapshot(),
        };
        written.writing = true;
        let (directory, hash, byte_limit) = (self.directory.clone(), self.hash, self.byte_limit);
        let shared = Arc::clone(&self.written);
        std::thread::spawn(move || {
            let result = save(&directory, hash, byte_limit, &checkpoint);
            if let Ok(mut written) = shared.lock() {
                written.writing = false;
                written.retry = !matches!(result, Ok(true));
                if result.is_ok() {
                    written.generation = generation;
                    written.live_revision = revision;
                }
            }
            persistence_succeeded(result);
        });
    }
}

fn load(
    directory: &Path,
    hash: [u8; 32],
    byte_limit: u64,
) -> Result<Option<Checkpoint>, ResourceLifecycleError> {
    let _guard = store::SAVE_LOCK
        .lock()
        .map_err(|_| ResourceLifecycleError::Task)?;
    let Some(checkpoint) = read(directory, hash, byte_limit)? else {
        return Ok(None);
    };
    if checkpoint.generation == 0 {
        return Err(aoe_map::ResourceOverlayError::InvalidSnapshot.into());
    }
    Ok(Some(checkpoint))
}

fn read(
    directory: &Path,
    hash: [u8; 32],
    byte_limit: u64,
) -> Result<Option<Checkpoint>, ResourceLifecycleError> {
    let path = store::path(directory, hash);
    let checkpoint: Option<Checkpoint> =
        store::load_json(&path, byte_limit).map_err(|error| match error {
            ResourceLifecycleError::Json(_) => ResourceLifecycleError::HerdJournal(path.clone()),
            other => other,
        })?;
    if checkpoint
        .as_ref()
        .is_some_and(|value| value.map_content_hash != hash)
    {
        return Err(aoe_map::ResourceOverlayError::WrongMap.into());
    }
    Ok(checkpoint)
}

fn save(
    directory: &Path,
    hash: [u8; 32],
    byte_limit: u64,
    checkpoint: &Checkpoint,
) -> Result<bool, ResourceLifecycleError> {
    let _guard = store::SAVE_LOCK
        .lock()
        .map_err(|_| ResourceLifecycleError::Task)?;
    let current = read(directory, hash, byte_limit)?;
    let previous = current.as_ref().map_or(0, |state| state.generation);
    if previous.checked_add(1) != Some(checkpoint.generation)
        || current.is_some_and(|state| state.tick > checkpoint.tick)
    {
        return Err(ResourceLifecycleError::StaleRevision);
    }
    let bytes = serde_json::to_vec(checkpoint)?;
    if bytes.len() as u64 > byte_limit {
        return Err(ResourceLifecycleError::TooLarge);
    }
    store::replace(directory, &store::path(directory, hash), &bytes)
}

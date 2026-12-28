//! A moment of a running game, kept to be looked at later: one save, played on without a new order
//! for a few seconds as a recording. Men who march or fight go on doing it, which is all that a
//! short look at a battle needs, and neither the AIs nor the rest of the game are kept.
use super::Result;
use super::game::{GameHeader, GameRecorder, Marks};
use crate::GameplayService;
use aoe_core::PlayerId;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The one save in `folder`.
fn save_in(folder: &Path) -> Result<PathBuf> {
    std::fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|end| end == "save"))
        .ok_or_else(|| "the folder holds no save".into())
}

impl GameplayService {
    /// Saves this match as it stands into the new `folder`, with the `names` its realms started with:
    /// a match laid from a list has forgotten them.
    pub async fn save_moment(
        &self,
        folder: &Path,
        names: BTreeMap<PlayerId, String>,
    ) -> Result<()> {
        std::fs::create_dir_all(folder)?;
        self.save_game_of(folder.to_owned(), "moment".to_owned(), names)
            .await?;
        Ok(())
    }

    /// Makes the recording of `ticks` ticks without orders from the save in `folder`, so that a
    /// server with `AOE_WATCH_GAME` shows it. The world must be restored once to be named.
    pub async fn record_moment(folder: &Path, packages: &Path, hz: u32, ticks: u64) -> Result<()> {
        let save = save_in(folder)?;
        let id = save
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or("the save has no name")?
            .to_owned();
        let service = Self::restored(folder, &id, packages, hz, None, Some(&id)).await?;
        let world = service.world.read().await;
        let start = world.tick().0;
        let header = GameHeader {
            revision: "a moment".to_owned(),
            save: id,
            start_tick: start,
            tick_hz: hz,
            initial_hash: world.canonical_hash(),
            cut: None,
        };
        drop(world);
        let marks = Marks {
            reached_every: 10,
            hash_every: 0,
        };
        // A folder tried before starts again.
        let _ = std::fs::remove_file(folder.join(super::game::ORDERS));
        let mut recorder = GameRecorder::create(folder, header, marks)?;
        for tick in start..start + ticks {
            recorder.stepped(tick, Vec::new(), &[], || [0; 32])?;
        }
        recorder.end(start + ticks)
    }
}

//! A moment of a running game, kept to be looked at later: one save, played on without a new order
//! for a few seconds. Men who march or fight go on doing it, which is all that a
//! short look at a battle needs, and neither the AIs nor the rest of the game are kept.
use super::Result;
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

    /// Reopen the actual save, without replay orders, a clock or new AI
    /// decisions. The arena driver advances each tick under the camera.
    pub async fn open_moment(folder: &Path, packages: &Path, hz: u32) -> Result<Self> {
        let save = save_in(folder)?;
        let id = save
            .file_stem()
            .and_then(|name| name.to_str())
            .ok_or("unnamed moment")?;
        // A game on a piece of the map names the piece beside its save.
        let cut = match std::fs::read(folder.join("cut.json")) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let service = Self::restored(folder, id, packages, (hz, cut), Some(id), None).await?;
        // The benchmark's scripted seat remains a human seat. Its arena
        // spectator authenticates like the live admin map.
        service.set_paused(true);
        Ok(service)
    }
}

impl crate::AppState {
    /// Set up an arena before accepting connections. Large views can span
    /// many messages, even while the driver is waiting for its first picture.
    pub async fn film_moment(&self, folder: &Path) -> Result<()> {
        if !crate::Config::arena_from_env() || self.match_admin_token.is_none() {
            return Err("filming a save requires a protected arena".into());
        }
        let packages = self
            .map_package_directory
            .as_deref()
            .ok_or("missing film map")?;
        let game =
            GameplayService::open_moment(folder, packages, crate::Config::DEFAULT_SIM_HZ).await?;
        *self.gameplay.write().await = game.clone();
        tokio::spawn(async move {
            loop {
                game.settle_paused().await;
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        });
        Ok(())
    }
}

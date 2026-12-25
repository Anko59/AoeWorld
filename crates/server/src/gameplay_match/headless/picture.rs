//! What a picture of a headless match needs beside its world: the land of its map as the small
//! map shows it, and the names of its realms (the film of the nightly game,
//! docs/scale/nightly-film.md).
use super::{HeadlessError, HeadlessMatch, open_source};
use aoe_core::PlayerId;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

impl HeadlessMatch {
    /// The land of the map `hash` as `GET /maps/{hash}/minimap` answers it (web/minimap.js).
    pub async fn land_picture(directory: &Path, hash: &str) -> Result<Vec<u8>, HeadlessError> {
        let (state, package) = open_source(directory, hash, false).await?;
        let provider =
            crate::maps::page_residency(&state, &package, Arc::new(AtomicBool::new(false)))
                .await
                .map_err(|(_, message)| HeadlessError(message))?;
        tokio::task::spawn_blocking(move || {
            crate::maps::package_minimap(&package, provider, None, &|| false)
        })
        .await
        .map_err(|_| HeadlessError("the land picture failed".to_owned()))?
        .map_err(|error| HeadlessError(format!("the land picture: {error:?}")))
    }

    /// The names the realms of this match started with; none when it was laid from a list.
    pub fn realm_names(&self) -> BTreeMap<PlayerId, String> {
        self.gameplay.seat_names()
    }
}

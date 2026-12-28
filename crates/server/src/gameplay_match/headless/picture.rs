//! What a picture of a headless match needs beside its world: the land of its map as the small
//! map shows it, and the names of its realms (the film of the nightly game,
//! docs/scale/nightly-film.md).
use super::{HeadlessError, HeadlessMatch, open_source};
use crate::maps::{MINIMAP_HEADER_BYTES, MinimapClass, MinimapError};
use aoe_core::PlayerId;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

impl HeadlessMatch {
    /// Water and relief of the map `hash`, in the form of `GET /maps/{hash}/minimap`
    /// (web/minimap.js). What grows there is left out: it comes from the CC BY-SA layer, which is
    /// never published (docs/geodata/licences.md).
    pub async fn land_picture(directory: &Path, hash: &str) -> Result<Vec<u8>, HeadlessError> {
        let (state, package) = open_source(directory, hash, false).await?;
        let provider =
            crate::maps::page_residency(&state, &package, Arc::new(AtomicBool::new(false)))
                .await
                .map_err(|(_, message)| HeadlessError(message))?;
        tokio::task::spawn_blocking(move || -> Result<Vec<u8>, MinimapError> {
            let mut raster = crate::maps::package_minimap(&package, provider, None, &|| false)?;
            water_and_relief(&mut raster);
            Ok(raster)
        })
        .await
        .map_err(|_| HeadlessError("the land picture failed".to_owned()))?
        .map_err(|error| HeadlessError(format!("the land picture: {error:?}")))
    }

    /// Labels in game tiles, with the same region names the spectator sees.
    /// No label lookup is needed on the tick path or for the AI.
    pub async fn province_labels(
        &self,
        directory: &Path,
        cut: Option<aoe_core::TileRect>,
    ) -> Vec<aoe_map::ProvinceLabel> {
        let Some(hash) = self.gameplay.map_hash() else {
            return Vec::new();
        };
        let path = directory.join(format!("{}.json", blake3::Hash::from(hash).to_hex()));
        let Ok(package) = crate::read_package(&path) else {
            return Vec::new();
        };
        let part = if let Some(rect) = cut {
            let world = self.gameplay.world.read().await;
            let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
                return Vec::new();
            };
            Some((rect, generator.clone()))
        } else {
            None
        };
        crate::maps::provinces::named_view(
            directory,
            &package,
            &crate::Config::geodata_cache(),
            part,
            &|| false,
        )
        .ok()
        .and_then(|bytes| serde_json::from_slice::<aoe_map::ProvinceView>(&bytes).ok())
        .map(|view| view.labels)
        .unwrap_or_default()
    }

    /// The names the realms of this match started with, keyed by player, including sparse stages.
    pub fn realm_names(&self) -> BTreeMap<PlayerId, String> {
        self.gameplay.seat_names()
    }
}

/// Every kind of ground becomes grass; water and the shade of the relief stay.
fn water_and_relief(raster: &mut [u8]) {
    let water = MinimapClass::Shore as u8..=MinimapClass::Ocean as u8;
    for sample in raster.iter_mut().skip(MINIMAP_HEADER_BYTES) {
        if !water.contains(&(*sample & 15)) {
            *sample = (*sample & 0xf0) | MinimapClass::Grass as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_of_the_film_says_nothing_of_what_grows_there() {
        let mut raster = vec![b'A', b'W', b'M', b'M', 4, 0, 0, 0];
        let header = raster.clone();
        raster.extend((0..14).map(|class| 0x90 | class));
        water_and_relief(&mut raster);
        assert_eq!(raster[..MINIMAP_HEADER_BYTES], header);
        let classes: Vec<u8> = raster[MINIMAP_HEADER_BYTES..]
            .iter()
            .map(|sample| sample & 15)
            .collect();
        assert_eq!(classes, [0, 0, 0, 0, 0, 0, 0, 0, 8, 9, 10, 11, 0, 0]);
        assert!(
            raster[MINIMAP_HEADER_BYTES..]
                .iter()
                .all(|sample| sample >> 4 == 9)
        );
    }
}

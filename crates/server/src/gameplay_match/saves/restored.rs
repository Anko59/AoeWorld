//! A save restored outside a server: replays, stages and recorded games.
use super::super::places;
use super::{read_save, resume_service};
use crate::GameplayService;
use crate::civilisations::Civilisations;
use aoe_core::{PlayerId, TileRect};
use aoe_map::{EnvironmentPageProvider, MapPackage};
use aoe_simulation::WorldSnapshot;
use std::{path::Path as FsPath, sync::Arc};

impl GameplayService {
    /// Restore through the ordinary save loader, including navigation and warmup,
    /// without starting any AI processes, sockets or tick clock.
    /// Restores `save` stepping at `hz`: a recording's own rate, since its
    /// ticks count in it (`Recording::tick_hz`).
    pub fn from_saved_replay(
        save: &FsPath,
        packages: &FsPath,
        hz: u32,
    ) -> Result<(Self, aoe_simulation::RestoreReport), String> {
        Self::from_saved_cut(save, packages, (hz, None), None, None)
    }
    /// `from_saved_replay` on the part of the map the game was played on,
    /// which a save does not tell.
    pub(crate) fn from_saved_cut(
        save: &FsPath,
        packages: &FsPath,
        (hz, cut): (u32, Option<TileRect>),
        opening: Option<&str>,
        civilisations: Option<&Civilisations>,
    ) -> Result<(Self, aoe_simulation::RestoreReport), String> {
        let id = save
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid save path")?;
        let mut loaded =
            read_save(save.parent().ok_or("save has no parent")?, id).map_err(|(_, e)| e)?;
        let bytes = std::fs::read(packages.join(format!("{}.json", loaded.card.map_hash)))
            .map_err(|e| e.to_string())?;
        let package: MapPackage = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        package.validate().map_err(|e| e.to_string())?;
        if package.content_hash_hex() != loaded.card.map_hash {
            return Err("save map identity mismatch".to_owned());
        }
        if let Some(first) = opening
            && package.environment.samples_per_axis > 0
            && places::invented(loaded.file.seats.iter().map(|s| s.name.as_deref()))
        {
            let cache = crate::Config::geodata_cache();
            if first == id {
                places::recorded(
                    &package,
                    cut,
                    &loaded.file.world,
                    &mut loaded.file.seats,
                    &cache,
                );
            } else if let Some(directory) = save.parent()
                && super::valid_id(first)
                && let Ok(start) = read_save(directory, first)
                && start.card.map_hash == loaded.card.map_hash
            {
                places::recorded(
                    &package,
                    cut,
                    &start.file.world,
                    &mut loaded.file.seats,
                    &cache,
                );
            }
        }
        let provider = if package.environment.samples_per_axis == 0 {
            None
        } else {
            Some(
                crate::map_store::PageResidency::open(packages, &package, &|| false)
                    .map_err(|e| e.to_string())?
                    as Arc<dyn EnvironmentPageProvider>,
            )
        };
        // A replay is measured: bake the package's static navigation and
        // water now, so no tick runs on lazy terrain beside a background bake.
        crate::map_store::navigation::prepare_package(
            &package,
            Some(packages),
            &|| false,
            &|_, _| {},
        )?;
        resume_service(
            package,
            provider,
            loaded,
            &|| false,
            Some(packages),
            (hz, cut, civilisations),
        )
        .map_err(|e| e.to_string())
    }
}

/// A save as it lies on disk, its world not restored: what a moment is cut from (`make fidelity`).
#[derive(Debug)]
pub struct ReadSave {
    /// The map package it was played on.
    pub map_hash: String,
    /// The seats people played.
    pub people: Vec<PlayerId>,
    pub world: WorldSnapshot,
}

impl ReadSave {
    /// Reads `save` and the card beside it (current save format only).
    pub fn open(save: &FsPath) -> Result<Self, String> {
        let id = save.file_stem().and_then(|s| s.to_str());
        let directory = save.parent().ok_or("save has no parent")?;
        let loaded = read_save(directory, id.ok_or("invalid save path")?).map_err(|(_, e)| e)?;
        let mut world = loaded.file.world;
        // Only measurements read a save this way: without the catalogue they say so and go on.
        if let Some(refs) = &loaded.card.civilisations {
            if crate::civilisations::Civilisations::installed()?.is_some() {
                if let Some((_, rules)) = crate::civilisations::resolve(refs, None)? {
                    world.put_civilisations(rules);
                }
            } else {
                eprintln!(
                    "civilisations: no catalogue here, this save is measured with the general \
                     civilisation"
                );
            }
        }
        let seats = loaded.file.seats.iter().enumerate();
        Ok(Self {
            map_hash: loaded.card.map_hash,
            people: seats
                .filter_map(|(slot, seat)| seat.human.then_some(PlayerId(slot as u16)))
                .collect(),
            world,
        })
    }
}

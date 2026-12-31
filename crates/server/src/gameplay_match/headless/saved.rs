//! A saved game read as a stage list for game-score comparisons.
use super::HeadlessError;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileCoord, TileRect};
use aoe_simulation::{StageList, StageUnit};
use std::path::Path;

/// A stage list and where it came from: what a start is cut from.
#[derive(Clone, Debug)]
pub struct SavedStart {
    /// The stage or save the list is of (`late`, a save's id).
    pub name: String,
    /// BLAKE3 of the file the list was read from, in hex.
    pub source_hash: String,
    /// The map package the list lies on.
    pub map_hash: String,
    pub list: StageList,
}

impl SavedStart {
    /// The list of a save, restored by the ordinary loader (current save format only).
    pub async fn from_save(
        save: &Path,
        packages: &Path,
        source_hash: String,
    ) -> Result<Self, HeadlessError> {
        let (service, _) = crate::GameplayService::from_saved_replay(
            save,
            packages,
            crate::Config::DEFAULT_SIM_HZ,
        )
        .map_err(HeadlessError)?;
        let hash = service
            .map_hash()
            .ok_or_else(|| HeadlessError("the save has no map".to_owned()))?;
        service.name_civilisations().await;
        let list = service
            .inspect_scale_world(|world| world.stage_list())
            .await;
        Ok(Self {
            name: save
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
            source_hash,
            map_hash: hash.iter().map(|byte| format!("{byte:02x}")).collect(),
            list,
        })
    }
}

fn tile_of(unit: &StageUnit) -> TileCoord {
    TileCoord::new(
        unit.position.x.div_euclid(FIXED_SUBUNITS_PER_TILE),
        unit.position.y.div_euclid(FIXED_SUBUNITS_PER_TILE),
    )
}

/// The part of `list` inside `rect`, in the tiles of a map cut at `rect`: the units standing in
/// it, the buildings wholly in it and the players that own a unit there.
pub fn cut_list(list: &StageList, rect: TileRect) -> StageList {
    let (dx, dy) = (
        rect.min.x * FIXED_SUBUNITS_PER_TILE,
        rect.min.y * FIXED_SUBUNITS_PER_TILE,
    );
    let units: Vec<StageUnit> = list
        .units
        .iter()
        .filter(|unit| rect.contains(tile_of(unit)))
        .map(|unit| {
            let mut unit = unit.clone();
            unit.position.x -= dx;
            unit.position.y -= dy;
            unit
        })
        .collect();
    let buildings = list
        .buildings
        .iter()
        .filter(|b| {
            b.footprint.min.x >= rect.min.x
                && b.footprint.min.y >= rect.min.y
                && b.footprint.max.x <= rect.max.x
                && b.footprint.max.y <= rect.max.y
        })
        .map(|b| {
            let mut b = b.clone();
            for corner in [&mut b.footprint.min, &mut b.footprint.max] {
                corner.x -= rect.min.x;
                corner.y -= rect.min.y;
            }
            b
        })
        .collect::<Vec<_>>();
    let players: Vec<_> = list
        .players
        .iter()
        .filter(|player| units.iter().any(|unit| unit.player == player.player))
        .cloned()
        .collect();
    // A player with buildings alone keeps its civilisation: some of them only it has.
    let owners: std::collections::BTreeSet<_> = units
        .iter()
        .map(|unit| unit.player)
        .chain(buildings.iter().map(|building| building.player))
        .collect();
    StageList {
        version: list.version,
        tick: list.tick,
        // They name the tiles of the whole map.
        resources: None,
        players,
        buildings,
        units,
        civilisations: list.civilisations.clone().map(|mut named| {
            named.seats.retain(|(player, _)| owners.contains(player));
            named
        }),
    }
}

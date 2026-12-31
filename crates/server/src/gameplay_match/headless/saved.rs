//! Starts of `ai-games` from a real game (#2316 task 7): a save read as a stage list, then either
//! the whole stage on its own map (the nightly late stage: 99 seats) or one of its challenges cut
//! to a tile rectangle (`challenge.rs`). Candidates sit on every other seat, the Rust reference
//! AI on the rest, and the record names the start and the candidate seats.
use super::challenge::{Challenge, choose, cut_list};
use super::{HeadlessError, HeadlessMatch, HeadlessPlan, open_source};
use aoe_core::{TileCoord, TileRect};
use aoe_simulation::StageList;
use serde::Serialize;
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

/// What a start was, for the result line.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StartRecord {
    /// `saved_cut` (a challenge cut from the list) or `stage` (the whole list).
    pub kind: &'static str,
    pub name: String,
    pub source_hash: String,
    pub map_hash: String,
    /// The tick the list was taken at.
    pub tick: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenge: Option<&'static str>,
    /// Half-open source tiles of a cut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rectangle: Option<TileRect>,
    /// The player of each seat in slot order, as the list numbers them.
    pub seat_players: Vec<u16>,
    /// The slots that play a candidate; every other seat plays the reference AI.
    pub candidate_seats: Vec<usize>,
}

/// A running start, its record and the config of every seat in slot order.
pub struct Started {
    pub game: HeadlessMatch,
    pub record: StartRecord,
    pub configs: Vec<aoe_ai::Config>,
}

/// The config of each of `seats` slots: even slots play `candidates` in turn (odd slots when
/// `flip`), the rest the default (reference) config. No candidates: every seat is the default.
fn seat_configs(
    seats: usize,
    candidates: &[aoe_ai::Config],
    flip: bool,
) -> (Vec<aoe_ai::Config>, Vec<usize>) {
    let mut taken = Vec::new();
    let configs = (0..seats)
        .map(|slot| {
            if candidates.is_empty() || (slot % 2 == 0) == flip {
                aoe_ai::Config::default()
            } else {
                taken.push(slot);
                candidates[(taken.len() - 1) % candidates.len()].clone()
            }
        })
        .collect();
    (configs, taken)
}

impl HeadlessMatch {
    /// Starts `start` whole (`challenge` none: `from_stage`) or cut to `challenge`, on the
    /// packages in `packages`, laying its units in the order of `seed`.
    pub async fn start_saved(
        start: &SavedStart,
        challenge: Option<Challenge>,
        packages: &Path,
        seed: u64,
        candidates: &[aoe_ai::Config],
        flip: bool,
    ) -> Result<Started, HeadlessError> {
        let (list, rectangle) = match challenge {
            None => (start.list.clone(), None),
            Some(challenge) => {
                let rectangle = pick(start, challenge, packages).await?;
                (cut_list(&start.list, rectangle), Some(rectangle))
            }
        };
        let players = Self::seat_players(&list);
        if players.is_empty() {
            return Err(HeadlessError("the start leaves no player a unit".into()));
        }
        let (configs, candidate_seats) = seat_configs(players.len(), candidates, flip);
        let plan = HeadlessPlan {
            package_directory: packages.to_owned(),
            map_hash: start.map_hash.clone(),
            seats: players.len(),
            seed,
            late_game_percent: None,
            record_orders: false,
            human: false,
            civilisations: None,
        };
        let game = match rectangle {
            Some(rectangle) => {
                Self::start_on_stage(&plan, Some(&configs), Some(rectangle), Some(list)).await?
            }
            None => {
                Self::from_stage_with_candidates(&plan, &list, Some(&configs))
                    .await?
                    .0
            }
        };
        let record = StartRecord {
            kind: if rectangle.is_some() {
                "saved_cut"
            } else {
                "stage"
            },
            name: start.name.clone(),
            source_hash: start.source_hash.clone(),
            map_hash: start.map_hash.clone(),
            tick: start.list.tick,
            challenge: challenge.map(Challenge::name),
            rectangle,
            seat_players: players.iter().map(|player| player.0).collect(),
            candidate_seats,
        };
        Ok(Started {
            game,
            record,
            configs,
        })
    }
}

async fn pick(
    start: &SavedStart,
    challenge: Challenge,
    packages: &Path,
) -> Result<TileRect, HeadlessError> {
    let package = crate::read_package(&packages.join(format!("{}.json", start.map_hash)))
        .map_err(|error| HeadlessError(error.to_string()))?;
    let side = i32::try_from(package.estimate.tiles_per_side)
        .map_err(|error| HeadlessError(error.to_string()))?;
    let world = match challenge {
        Challenge::River => Some(river_world(packages, &start.map_hash).await?),
        _ => None,
    };
    let river = |tile: TileCoord| {
        world.as_ref().is_some_and(|world| {
            let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
                return false;
            };
            matches!(
                generator.water_at_with_cancel(tile, &|| false),
                Ok(Some(aoe_map::WaterKind::River))
            )
        })
    };
    choose(&start.list, challenge, side, &river).ok_or_else(|| {
        HeadlessError(format!(
            "the {} challenge finds no place in {}",
            challenge.name(),
            start.name
        ))
    })
}

/// The source world's terrain, read only: no navigation, nothing written to the store.
async fn river_world(
    packages: &Path,
    map_hash: &str,
) -> Result<aoe_simulation::GameWorld, HeadlessError> {
    use aoe_map::EnvironmentPageProvider;
    use std::sync::{Arc, atomic::AtomicBool};
    let (state, package) = open_source(packages, map_hash, false).await?;
    let provider = crate::maps::page_residency(&state, &package, Arc::new(AtomicBool::new(false)))
        .await
        .map_err(|(_, message)| HeadlessError(message))?;
    tokio::task::spawn_blocking(move || {
        match provider {
            Some(provider) => aoe_simulation::GameWorld::from_page_provider(
                package,
                provider as Arc<dyn EnvironmentPageProvider>,
            ),
            None => aoe_simulation::GameWorld::from_map(package),
        }
        .map_err(|error| HeadlessError(error.to_string()))
    })
    .await
    .map_err(|_| HeadlessError("the world task failed".to_owned()))?
}

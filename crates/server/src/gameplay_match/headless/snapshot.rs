//! A headless match put back from the bytes of a snapshot (the game score's counted plays): the
//! world is restored as a save restores it, and the AIs start again from what their players own.
use super::{HeadlessError, HeadlessMatch, HeadlessPlan, open, open_source};
use crate::gameplay::SlotSetup;
use crate::gameplay_match::places::Places;
use crate::gameplay_match::{MatchRules, construction};
use crate::{AppState, Config, GameplayService};
use aoe_core::{PlayerId, TileRect};
use aoe_map::{EnvironmentPageProvider, MapPackage};
use aoe_simulation::{CivilisationRefs, GameWorld, WorldSnapshot};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, atomic::AtomicBool};

impl HeadlessMatch {
    /// Ground for a moment, in the coordinates of the original match.
    pub async fn bare_region(
        directory: &Path,
        hash: &str,
        cut: Option<TileRect>,
    ) -> Result<GameWorld, HeadlessError> {
        if cut.is_none() {
            return Self::bare_world(directory, hash).await;
        }
        Ok(Self::stage_ground(directory, hash, cut).await?.2)
    }

    pub(super) async fn stage_ground(
        directory: &Path,
        hash: &str,
        cut: Option<TileRect>,
    ) -> Result<(AppState, MapPackage, GameWorld), HeadlessError> {
        let (state, package) = open_source(directory, hash, cut.is_none()).await?;
        let world = if let Some(cut) = cut {
            cut_world(&state, package.clone(), directory, cut).await?
        } else {
            Self::bare_world(directory, hash).await?
        };
        Ok((state, package, world))
    }

    /// Resume a whole-map league game. Keep every slot, even a realm that
    /// fell. Only the scripted person in slot zero stays outside the ranking.
    pub async fn resume_night(
        plan: &HeadlessPlan,
        configs: &[aoe_ai::Config],
        save: &Path,
        combat: Vec<[u64; 2]>,
    ) -> Result<Self, HeadlessError> {
        let directory = &plan.package_directory;
        let (state, package) = open(directory, &plan.map_hash).await?;
        let (service, _) = GameplayService::from_saved_cut(
            save,
            directory,
            (Config::DEFAULT_SIM_HZ, None),
            None,
            plan.civilisations.as_ref(),
        )
        .map_err(HeadlessError)?;
        let seats = service.slot_infos().await;
        if service.map_hash() != Some(package.content_hash)
            || !plan.human
            || seats
                .iter()
                .enumerate()
                .any(|(i, slot)| slot.human != (i == 0) || usize::from(slot.player.0) != i)
            || seats.len() != plan.seats
            || configs.len() + 1 != plan.seats
            || combat.len() != configs.len()
        {
            return Err(HeadlessError(
                "wrong map or seats for league save".to_owned(),
            ));
        }
        let mut game = Self::with_gameplay(&state, service, plan, Some(configs), false).await;
        game.saved_combat = combat;
        Ok(game)
    }

    /// The world now, as the bytes `from_snapshot` reads.
    pub async fn snapshot_bytes(&self) -> Result<Vec<u8>, HeadlessError> {
        let mut snapshot = self.snapshot().await?;
        let named = self
            .gameplay
            .inspect_scale_world(|world| world.civilisation_refs())
            .await;
        if named.is_some() {
            snapshot.take_civilisations();
        }
        postcard::to_allocvec(&(named, snapshot)).map_err(|error| HeadlessError(error.to_string()))
    }

    /// The world now.
    pub async fn snapshot(&self) -> Result<WorldSnapshot, HeadlessError> {
        let hash = self
            .gameplay
            .map_hash()
            .ok_or_else(|| HeadlessError("this match has no map to snapshot".to_owned()))?;
        self.gameplay
            .inspect_scale_world(|world| world.snapshot(hash))
            .await
            .ok_or_else(|| HeadlessError("this world cannot be snapshotted".to_owned()))
    }

    /// The tick, and the players that own a unit: the seats `from_snapshot` makes, in slot order.
    pub async fn seats_now(&self) -> (u64, Vec<PlayerId>) {
        self.gameplay
            .inspect_scale_world(|world| {
                let owners: BTreeSet<_> = world.units().map(|unit| unit.player).collect();
                (world.tick().0, owners.into_iter().collect())
            })
            .await
    }

    /// The match of a snapshot's `bytes` on the plan's map, or on the part `cut` of it that the
    /// game was played on. Each player that owns a unit gets a seat, and the person of the
    /// snapshot keeps theirs when the plan asks for one. `candidates` has one config a seat; without it all are the default.
    pub async fn from_snapshot(
        plan: &HeadlessPlan,
        bytes: &[u8],
        cut: Option<TileRect>,
        candidates: Option<&[aoe_ai::Config]>,
    ) -> Result<Self, HeadlessError> {
        let (named, mut snapshot): (Option<CivilisationRefs>, WorldSnapshot) =
            postcard::from_bytes(bytes).map_err(|error| HeadlessError(error.to_string()))?;
        if named.is_none() && plan.civilisations.is_some() {
            return Err(HeadlessError(
                "a catalogue was given for a game played without civilisations".into(),
            ));
        }
        let mut catalogue = None;
        if let Some(named) = &named
            && let Some((found, rules)) =
                crate::civilisations::resolve(named, plan.civilisations.as_ref())
                    .map_err(HeadlessError)?
        {
            snapshot.put_civilisations(rules);
            catalogue = Some(found.hash());
        }
        let (directory, hash) = (&plan.package_directory, &plan.map_hash);
        let (state, package, mut world) = Self::stage_ground(directory, hash, cut).await?;
        if cut.is_some() {
            let owners: BTreeSet<_> = snapshot.units.iter().map(|unit| unit.unit.player).collect();
            world.set_limits(MatchRules::default().limits(owners.len()));
        }
        world
            .restore_snapshot_with_probe(
                std::borrow::Cow::Owned(snapshot),
                package.content_hash,
                &|| false,
                &mut |_| {},
            )
            .map_err(|error| HeadlessError(format!("the snapshot cannot be restored: {error}")))?;
        if let Some(catalogue) = catalogue {
            world.set_civilisation_catalogue(catalogue);
        }
        let mut primary = BTreeMap::new();
        for unit in world.units() {
            let id = primary.entry(unit.player).or_insert(unit.id);
            *id = (*id).min(unit.id);
        }
        let mut setups: Vec<SlotSetup> = primary
            .into_iter()
            .map(|(player, primary_unit_id)| SlotSetup {
                player,
                primary_unit_id,
                human: false,
            })
            .collect();
        if plan.human {
            super::stage::seat_person(&world, &mut setups);
        }
        if setups.is_empty() {
            return Err(HeadlessError(
                "the snapshot leaves no player a unit".to_owned(),
            ));
        }
        if let Some(configs) = candidates
            && configs.len() != setups.len() - usize::from(plan.human)
        {
            return Err(HeadlessError(format!(
                "expected one candidate per AI seat, the snapshot has {}",
                setups.len()
            )));
        }
        let place = Places::new(&package, cut, plan.seed, &state.geodata_cache_directory);
        let names = place.names(&world, &setups);
        let service = GameplayService::from_named_world_slots(
            world,
            setups,
            Some(package.content_hash),
            None,
            names,
        );
        Ok(Self::with_gameplay(&state, service, plan, candidates, false).await)
    }
}

/// The empty world of a part of a map, as a match on it is built.
async fn cut_world(
    state: &AppState,
    package: MapPackage,
    directory: &Path,
    cut: TileRect,
) -> Result<GameWorld, HeadlessError> {
    let provider = crate::maps::page_residency(state, &package, Arc::new(AtomicBool::new(false)))
        .await
        .map_err(|(_, message)| HeadlessError(message))?
        .map(|provider| provider as Arc<dyn EnvironmentPageProvider>);
    let directory = directory.to_owned();
    tokio::task::spawn_blocking(move || {
        let failed = |error: &dyn std::fmt::Display| HeadlessError(error.to_string());
        let mut world =
            construction::ground(package, provider, Some(cut), Some(&directory), &|| false)
                .map_err(|error| failed(&error))?;
        world.set_tick_hz(Config::sim_hz_from_env());
        world
            .prepare_navigation(&|| false)
            .map_err(|error| failed(&error))?;
        Ok(world)
    })
    .await
    .map_err(|_| HeadlessError("the world task failed".to_owned()))?
}

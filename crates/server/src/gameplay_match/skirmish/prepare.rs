use super::{Phase, StartRequest, levels};
use crate::{
    AppState,
    gameplay_match::{MatchPaths, MatchRules, fresh_seed, hex, play_ai_seats, saves},
    maps,
};
use aoe_map::{EnvironmentPageProvider, MapPackage};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};

/// Makes the match, swaps it in and starts the AI hosts.
pub(super) async fn prepare(
    state: &AppState,
    id: u64,
    package: MapPackage,
    request: StartRequest,
    resume: Option<Box<saves::Loaded>>,
    cancelled: &Arc<AtomicBool>,
    placed: &Arc<AtomicUsize>,
) -> Result<(), String> {
    let provider = maps::page_residency(state, &package, cancelled.clone())
        .await
        .map_err(|(_, error)| error)?;
    if !state.skirmish.advance(id, Phase::PlacingVillages) {
        return Ok(());
    }
    let opponents = request.opponents;
    let seed = fresh_seed();
    let list = state.skirmish.ai_levels;
    let (ai, lost_ai) = match &resume {
        Some(loaded) => levels::saved(list, &loaded.card.ai),
        None => {
            let names = request.levels.as_deref();
            let play = (state.ai_runtime, seed);
            let ai = levels::requested(list, names, opponents, false, play)?;
            (ai, None)
        }
    };
    if let Some(warning) = lost_ai {
        tracing::warn!(%warning);
        let mut inner = state.skirmish.lock();
        if inner.status.id == id {
            inner.status.warning = Some(warning);
        }
    }
    let mut humans = vec![false; opponents + 1];
    humans[0] = true;
    tracing::info!(seed, "village layout seed");
    let started = Instant::now();
    let mut rules = MatchRules::default().with_seed(seed);
    rules.relic_victory = request.relic_victory;
    if resume.is_none() {
        if let Some(catalog) = &state.skirmish.catalog {
            rules.civilisations = catalog.seats(request.civilisations.as_deref(), humans.len());
        }
        let gazetteer = crate::gameplay_match::seats::cities::ensure_gazetteer(
            state.map_worker.clone(),
            state.geodata_cache_directory.clone(),
        );
        if let Err(warning) = gazetteer.await {
            tracing::error!(%warning, "seats get fallback realm names, not real cities");
            let mut inner = state.skirmish.lock();
            if inner.status.id == id {
                inner.status.warning = Some(warning);
            }
        }
    }
    let (service, (restore_us, restore_phases_us)) = saves::build(
        package,
        provider.map(|value| value as Arc<dyn EnvironmentPageProvider>),
        resume,
        humans,
        (rules, placed.clone()),
        cancelled.clone(),
        MatchPaths::from_state(state),
    )
    .await?;
    tracing::info!(
        seats = opponents + 1,
        seconds = started.elapsed().as_secs_f64(),
        restore_us,
        restore_phases_us,
        "skirmish match created"
    );
    service.choose_ai(&ai).await;
    if !state.skirmish.advance(id, Phase::StartingAi) {
        return Ok(());
    }
    let tokens: Vec<String> = service
        .slot_infos()
        .await
        .into_iter()
        .filter(|slot| !slot.human)
        .map(|slot| hex(slot.token))
        .collect();
    let world_id = service.world_id();
    let previous = {
        let mut gameplay = state.gameplay.write().await;
        let mut inner = state.skirmish.lock();
        if inner.status.id != id
            || !inner.status.phase.active()
            || inner.starter_world != Some(gameplay.world_id())
        {
            return Err("the starting world was replaced".to_owned());
        }
        inner.starter_world = Some(world_id);
        std::mem::replace(&mut *gameplay, service)
    };
    previous.retire(world_id).await;
    state.generation.fetch_add(1, Ordering::SeqCst);
    let rust = play_ai_seats(state, state.ai_runtime).await > 0;
    let launch = state.skirmish.launch.as_ref();
    if let Some(launch) = launch.filter(|_| opponents > 0 && !rust) {
        let fleet = launch.spawn(world_id, &tokens)?;
        let mut inner = state.skirmish.lock();
        if inner.status.id == id && inner.status.phase.active() {
            inner.fleet = Some(fleet);
        }
    }
    state.skirmish.advance(id, Phase::ConnectingAi);
    Ok(())
}

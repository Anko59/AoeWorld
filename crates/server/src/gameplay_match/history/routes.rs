use super::{History, Journal, PlayerId, REFERENCE_HZ, archive, io, window::Window};
use crate::{AppState, GameplayService, gameplay_transport::same_token, maps::controller_token};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

const PAGE_POINTS: usize = 256;
const ZOOM_SECONDS: u64 = 1200;
static SUBSCRIPTIONS: Semaphore = Semaphore::const_new(1024);
static READERS: Semaphore = Semaphore::const_new(8);

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum View {
    Economy,
    Military,
    Territory,
}

impl View {
    fn gauges(self) -> &'static [usize] {
        match self {
            Self::Economy => &[0, 1, 2, 3, 4, 5, 6],
            Self::Military => &[7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22],
            Self::Territory => &[17, 18],
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    view: View,
    from: Option<u64>,
    until: Option<u64>,
    after: Option<u64>,
    opponent: Option<u16>,
    world: Option<String>,
    recent: Option<u64>,
}

#[derive(Serialize)]
struct Page {
    world: String,
    hz: u32,
    now: u64,
    available_through: Option<u64>,
    opponents: Vec<(u16, String)>,
    rows: Vec<Row>,
}

#[derive(Serialize)]
pub(super) struct Row {
    start: u64,
    tick: u64,
    gap: Option<[u64; 2]>,
    gauges: Vec<Vec<[u64; 2]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rate: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    productivity: Option<[f64; 4]>,
    /// Measured and villager ticks the two rates divide by, so the client can
    /// average neighbouring windows by their true lengths.
    #[serde(skip_serializing_if = "Option::is_none")]
    span: Option<[u64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    encounter: Option<[u64; 6]>,
}

impl Row {
    pub(super) fn from_window(window: Window, view: View, encounter: Option<[u64; 6]>) -> Self {
        let economy = matches!(view, View::Economy) && window.gap.is_none();
        Self {
            start: window.start,
            tick: window.tick,
            gap: window.gap,
            gauges: view
                .gauges()
                .iter()
                .map(|&index| {
                    let g = window.gauges[index];
                    let mut points = vec![g.first, g.min, g.max, g.last];
                    points.sort_unstable();
                    points.dedup();
                    points
                })
                .collect(),
            rate: (economy && window.measured_ticks > 0)
                .then(|| per_minute(window.deliveries, window.measured_ticks)),
            productivity: (economy && window.villager_ticks > 0)
                .then(|| per_minute(window.villager_deliveries, window.villager_ticks)),
            span: economy.then_some([window.measured_ticks, window.villager_ticks]),
            encounter,
        }
    }
}

fn per_minute(amounts: [u64; 4], ticks: u64) -> [f64; 4] {
    amounts.map(|n| n as f64 * (60.0 * f64::from(REFERENCE_HZ)) / ticks as f64)
}

async fn page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(selection): Query<Selection>,
) -> Result<impl IntoResponse, StatusCode> {
    let token = controller_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let service = state.gameplay.read().await.clone();
    let slot = service
        .slots
        .iter()
        .find(|s| s.human && same_token(s.token, token))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let viewer = slot.player;
    let world = format!("{:016x}", service.world_id());
    if selection
        .world
        .as_ref()
        .is_some_and(|requested| *requested != world)
    {
        return Err(StatusCode::CONFLICT);
    }
    let _subscription = SUBSCRIPTIONS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let history = service.history.clone();
    history.wait_for_sample(&selection).await;
    let now = service.world.read().await.statistics_tick();
    let active = state.gameplay.read().await.world_id();
    if active != service.world_id() {
        return Err(StatusCode::CONFLICT);
    }
    let permit = READERS
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        read(&service, history, world, viewer, selection, now)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|error| {
        tracing::warn!(%error, "kingdom history read failed");
        StatusCode::SERVICE_UNAVAILABLE
    })?;
    if state.gameplay.read().await.world_id() != active {
        return Err(StatusCode::CONFLICT);
    }
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(result)))
}

impl History {
    async fn wait_for_sample(&self, selection: &Selection) {
        let (Some(after), Some(journal)) = (selection.after, &self.journal) else {
            return;
        };
        let mut committed = journal.committed.clone();
        let _ = tokio::time::timeout(
            Duration::from_secs(12),
            committed.wait_for(|at| at.is_some_and(|tick| tick > after)),
        )
        .await;
    }
}

fn read(
    service: &GameplayService,
    history: Arc<History>,
    world: String,
    viewer: PlayerId,
    selection: Selection,
    now: u64,
) -> io::Result<Page> {
    let mut page = Page {
        world,
        hz: REFERENCE_HZ,
        now,
        available_through: None,
        opponents: Vec::new(),
        rows: Vec::new(),
    };
    let Some(journal) = &history.journal else {
        return Ok(page);
    };
    let segments = journal.segments();
    page.available_through = segments.last().map(|(_, through)| *through);
    let recent = selection.recent.map_or(0, |seconds| {
        now.saturating_sub(seconds.min(ZOOM_SECONDS) * u64::from(REFERENCE_HZ))
    });
    let from = selection
        .from
        .unwrap_or(recent)
        .max(selection.after.map_or(0, |at| at.saturating_add(1)));
    let until = selection.until.unwrap_or(now).min(now);
    let mut opponents = BTreeSet::new();
    if matches!(selection.view, View::Military) {
        for (root, through) in &segments {
            opponents.extend(archive::opponents(root, viewer, *through)?);
        }
    }
    page.opponents = service
        .slots
        .iter()
        .filter(|s| opponents.contains(&s.player))
        .map(|s| {
            (
                s.player.0,
                s.name
                    .clone()
                    .unwrap_or_else(|| format!("Realm {}", u32::from(s.player.0) + 1)),
            )
        })
        .collect();
    let opponent = selection
        .opponent
        .map(PlayerId)
        .filter(|opponent| page.opponents.iter().any(|(id, _)| *id == opponent.0));
    let tail = journal.tail(viewer, from, until, page.available_through);
    for window in read_windows(&segments, viewer, from, until, tail)? {
        let score = opponent
            .map(|opponent| encounter(&segments, viewer, opponent, window.tick))
            .transpose()?;
        page.rows
            .push(Row::from_window(window, selection.view, score));
    }
    Ok(page)
}

pub(super) fn read_windows(
    segments: &[(std::path::PathBuf, u64)],
    viewer: PlayerId,
    from: u64,
    until: u64,
    tail: Vec<Window>,
) -> io::Result<Vec<Window>> {
    let count = segments.len().max(1);
    let budget = PAGE_POINTS - tail.len();
    let native = until.saturating_sub(from) <= ZOOM_SECONDS * u64::from(REFERENCE_HZ);
    let per_segment = if native {
        budget
    } else {
        (budget / count).max(1)
    };
    let tail_from = tail.first().map(|window| window.tick);
    let mut archive_windows = Vec::new();
    for (i, (root, through)) in segments.iter().enumerate() {
        let last = i + 1 == count;
        let end = if let (true, Some(tick)) = (last, tail_from) {
            until.min(tick.saturating_sub(1))
        } else {
            until
        };
        let end = end.min(*through);
        if from <= end && tail_from != Some(0) {
            archive_windows.extend(archive::read(root, viewer, from, end, per_segment)?);
        }
    }
    let stride = archive_windows.len().div_ceil(budget).max(1);
    let mut overview = Vec::new();
    for (ordinal, window) in archive_windows.into_iter().enumerate() {
        super::window::push_bounded(&mut overview, window, stride, ordinal);
    }
    overview.extend(tail);
    Ok(overview)
}

fn encounter(
    segments: &[(std::path::PathBuf, u64)],
    viewer: PlayerId,
    opponent: PlayerId,
    at: u64,
) -> io::Result<[u64; 6]> {
    let mut total = [0; 6];
    for (path, through) in segments {
        for (n, next) in total.iter_mut().zip(archive::encounter(
            path,
            viewer,
            opponent,
            at.min(*through),
        )?) {
            *n += next;
        }
    }
    Ok(total)
}

impl Journal {
    fn tail(&self, viewer: PlayerId, from: u64, until: u64, through: Option<u64>) -> Vec<Window> {
        let recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        recent
            .tail
            .iter()
            .enumerate()
            .filter_map(|(i, sample)| {
                if i == 0
                    || sample.tick < from
                    || sample.tick > until
                    || through.is_none_or(|at| sample.tick > at)
                {
                    return None;
                }
                let row = sample
                    .realms
                    .binary_search_by_key(&viewer, |row| row.player)
                    .ok()?;
                let prior = recent.tail[i - 1].tick;
                let gap = (prior < sample.start).then_some([prior, sample.start]);
                Some(Window::new(
                    sample.start,
                    sample.tick,
                    gap,
                    sample.realms[row].clone(),
                ))
            })
            .collect()
    }
}

pub(in crate::gameplay_match) fn routes() -> Router<AppState> {
    Router::new().route("/match/history", get(page))
}

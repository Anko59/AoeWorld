//! Decode bounded HUD selections and reuse large uploads at HUD cadence.
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::MAX_SUBSCRIBED_UNITS;
use axum::{extract::DefaultBodyLimit, http::StatusCode};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex},
};

const INLINE_IDS: usize = 64;
const REPORT_BYTES: usize = MAX_SUBSCRIBED_UNITS * 22 + 512;

pub(crate) fn body_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(REPORT_BYTES)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    #[serde(default)]
    selected: Vec<EntityId>,
    selection: Option<String>,
    #[serde(default)]
    pub(crate) fallen: Vec<EntityId>,
    pub(crate) alert: Option<[i32; 2]>,
    pub(crate) world: Option<String>,
}

impl Request {
    pub(crate) fn select(
        &mut self,
        world: u64,
        viewer: PlayerId,
    ) -> Result<(Arc<[EntityId]>, Option<u64>), StatusCode> {
        if self.selected.len() > MAX_SUBSCRIBED_UNITS || self.fallen.len() > MAX_SUBSCRIBED_UNITS {
            return Err(StatusCode::BAD_REQUEST);
        }
        self.fallen.sort_unstable();
        self.fallen.dedup();
        if let Some(key) = &self.selection {
            if !self.selected.is_empty() {
                return Err(StatusCode::BAD_REQUEST);
            }
            let key = key.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
            let selected = get(world, viewer, key).ok_or(StatusCode::GONE)?;
            return Ok((selected, Some(key)));
        }
        let mut ids = std::mem::take(&mut self.selected);
        let retain = ids.len() > INLINE_IDS;
        ids.sort_unstable();
        ids.dedup();
        let selected: Arc<[EntityId]> = ids.into();
        let key = retain.then(|| remember(world, viewer, selected.clone()));
        Ok((selected, key))
    }
}

const MAX_GROUPS: usize = 2048;
const MAX_IDS: usize = 4 * 1024 * 1024;

struct Selection {
    world: u64,
    viewer: PlayerId,
    ids: Arc<[EntityId]>,
}

#[derive(Default)]
struct Selections {
    next: u64,
    ids: usize,
    groups: BTreeMap<u64, Selection>,
}

static SELECTIONS: LazyLock<Mutex<Selections>> = LazyLock::new(Mutex::default);

fn remember(world: u64, viewer: PlayerId, ids: Arc<[EntityId]>) -> u64 {
    let mut cache = SELECTIONS.lock().unwrap_or_else(|e| e.into_inner());
    while (cache.groups.len() == MAX_GROUPS || cache.ids + ids.len() > MAX_IDS)
        && let Some((_, oldest)) = cache.groups.pop_first()
    {
        cache.ids -= oldest.ids.len();
    }
    cache.next += 1;
    let key = cache.next;
    cache.ids += ids.len();
    cache.groups.insert(key, Selection { world, viewer, ids });
    key
}

fn get(world: u64, viewer: PlayerId, key: u64) -> Option<Arc<[EntityId]>> {
    SELECTIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .groups
        .get(&key)
        .filter(|selection| selection.world == world && selection.viewer == viewer)
        .map(|selection| selection.ids.clone())
}

//! The authenticated performance report can walk the retained world.
//! Keep those walks and process measurements out of tick and health probes.
use super::GameplayService;
use std::collections::{BTreeMap, VecDeque};

pub(crate) fn vector<T>(values: &Vec<T>) -> usize {
    values.capacity() * size_of::<T>()
}

pub(crate) fn deque<T>(values: &VecDeque<T>) -> usize {
    values.capacity() * size_of::<T>()
}

pub(crate) fn tree<K, V>(values: &BTreeMap<K, V>) -> usize {
    values.len() * (size_of::<K>() + size_of::<V>())
}

pub(crate) fn fog(state: &aoe_protocol::FogState) -> usize {
    vector(&state.tiles) + vector(&state.overview)
}

#[derive(Default, serde::Serialize)]
struct Delivery {
    sessions_bytes: usize,
    baselines_bytes: usize,
    move_queues_bytes: usize,
    pending_bytes: usize,
    pending_commands: usize,
    pending_acks: usize,
    pending_minimaps: usize,
    queued_messages: usize,
    /// None while a broadcast holds the frame. Never clone the Arc here.
    shared_frame_bytes: Option<usize>,
}

impl GameplayService {
    async fn delivery_storage(&self) -> Delivery {
        let mut usage = Delivery {
            shared_frame_bytes: self
                .fanout_probe
                .with_last_frame(|frame| frame.storage_bytes()),
            ..Default::default()
        };
        let sessions = self.sessions.lock().await;
        usage.sessions_bytes = tree(&sessions);
        let mut queues = std::collections::BTreeSet::new();
        let mut resources = std::collections::BTreeSet::new();
        for s in sessions.values() {
            let moves = &s.resident_move_queues;
            if queues.insert(std::sync::Arc::as_ptr(moves)) {
                usage.move_queues_bytes += vector(moves)
                    + moves
                        .iter()
                        .map(|q| vector(&q.destinations) + vector(&q.order_ids))
                        .sum::<usize>();
            }
            if resources.insert(std::sync::Arc::as_ptr(&s.resident_resources)) {
                usage.baselines_bytes += vector(&s.resident_resources);
            }
            usage.baselines_bytes += vector(&s.resident.units)
                + tree(&s.resident_players)
                + tree(&s.resident_buildings)
                + s.resident_buildings
                    .values()
                    .map(|b| vector(&b.production_queue) + vector(&b.garrison))
                    .sum::<usize>()
                + vector(&s.resident_animals)
                + vector(&s.resident_projectiles)
                + s.resident_fog.as_ref().map_or(0, fog);
            usage.pending_bytes += deque(&s.pending_acks)
                + deque(&s.acknowledgements)
                + deque(&s.subscription_times)
                + deque(&s.pending);
            usage.pending_commands += s.pending.len();
            usage.pending_acks += s.pending_acks.len();
            usage.pending_minimaps += usize::from(s.pending_minimap.is_some());
            if let Some(aoe_protocol::GameplayServerMessage::Minimap {
                units,
                buildings,
                forces,
            }) = &s.pending_minimap
            {
                usage.pending_bytes += vector(units) + vector(buildings) + vector(forces);
            }
            usage.queued_messages += s.sender.max_capacity() - s.sender.capacity();
        }
        usage
    }
}

#[derive(Default)]
pub(super) struct Detail {
    pub(super) simulation: BTreeMap<&'static str, usize>,
    pub(super) navigation: Option<std::sync::Arc<aoe_map::NavigationSnapshot>>,
}

#[derive(Default, serde::Serialize)]
pub(crate) struct HostStorage {
    pub(crate) terrain_cache_bytes: usize,
    pub(crate) static_files_bytes: usize,
    pub(crate) tick_history_bytes: usize,
    pub(crate) minimap_cache_bytes: usize,
    pub(crate) environment_pages_bytes: usize,
}

#[derive(serde::Serialize)]
pub(crate) struct AdminMemory {
    #[serde(flatten)]
    base: super::MemoryUsage,
    simulation_bytes: BTreeMap<&'static str, usize>,
    delivery: Delivery,
    initial_terrain_bytes: usize,
    #[serde(flatten)]
    host: HostStorage,
    navigation_heap_bytes: usize,
    resource_journal_bytes: usize,
    history_recent_bytes: usize,
    ai_mirror_bytes: usize,
    ai_terrain_bytes: usize,
    ai_observations: usize,
    ai_observation_bytes: usize,
    /// Sum of the measured owners, excluding mapped snapshots. Includes
    /// spare capacity and may exceed anonymous RSS on a sparse world.
    accounted_heap_bytes: usize,
    process: Option<super::process::Process>,
}

impl GameplayService {
    pub(crate) async fn admin_memory(&self, host: HostStorage) -> AdminMemory {
        let mut detail = Detail::default();
        let base = self.sample_memory(Some(&mut detail)).await;
        let simulation_bytes = detail.simulation;
        let navigation_heap_bytes =
            crate::map_store::navigation::snapshot_heap_bytes(detail.navigation);
        let delivery = self.delivery_storage().await;
        let initial_terrain_bytes = self.initial_terrain_bytes();
        let resource_journal_bytes = self
            .resource_journal
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .storage_bytes();
        let history_recent_bytes = self.history.recent_bytes();
        let (ai_mirror_bytes, ai_terrain_bytes) = self.ai_seats.mirror_storage();
        let (ai_observations, ai_observation_bytes) = self.ai_seats.observation_storage();
        let accounted_heap_bytes = simulation_bytes.values().sum::<usize>()
            + delivery.sessions_bytes
            + delivery.baselines_bytes
            + delivery.move_queues_bytes
            + delivery.pending_bytes
            + delivery.shared_frame_bytes.unwrap_or_default()
            + navigation_heap_bytes
            + host.terrain_cache_bytes
            + host.static_files_bytes
            + host.tick_history_bytes
            + host.minimap_cache_bytes
            + host.environment_pages_bytes
            + initial_terrain_bytes
            + resource_journal_bytes
            + history_recent_bytes
            + ai_mirror_bytes
            + ai_terrain_bytes
            + ai_observation_bytes
            + base.walk_cache.retained_bytes
            + base.portal_cache.retained_bytes
            + base.resource_cache.retained_bytes
            + base.route_cache.retained_bytes;
        // No world, session or terrain lock held while reading process mappings.
        let process = tokio::task::spawn_blocking(super::process::sample)
            .await
            .ok()
            .flatten();
        AdminMemory {
            base,
            simulation_bytes,
            delivery,
            initial_terrain_bytes,
            host,
            navigation_heap_bytes,
            resource_journal_bytes,
            history_recent_bytes,
            ai_observations,
            ai_observation_bytes,
            ai_mirror_bytes,
            ai_terrain_bytes,
            accounted_heap_bytes,
            process,
        }
    }
}

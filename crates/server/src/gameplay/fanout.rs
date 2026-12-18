//! Building every session's view of one tick from a single read of the world.
//! Nothing here touches session state, so it runs on worker threads while the
//! world is only read; `deliver` then diffs and sends under the session lock.
use super::Subscription;
use super::economy::{self, wire_building_state};
use super::frame::{Lens, Scratch, UnitFrame};
use aoe_core::{EntityId, PlayerId, Tick};
use aoe_protocol::{
    AnimalState, FogState, GameplayBuildingState, GameplayPlayerState, ProjectileState,
};
use aoe_simulation::GameWorld;
use nearby::Nearby;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Idle AI sessions still hear the clock this often (in ticks).
pub(super) const AI_HEARTBEAT_TICKS: u64 = 10;
/// An AI's fog view is rebuilt at most this often (in ticks).
pub(super) const AI_FOG_TICKS: u64 = 20;

/// A subscribed session's inputs to one tick, copied out of the session lock.
pub(super) struct View {
    pub session_id: u64,
    pub subscription: Subscription,
    pub vision: Option<u64>,
    pub fog_disabled: Option<bool>,
    pub viewer: PlayerId,
    pub primary: EntityId,
    pub ai: bool,
    pub watch_towns: bool,
    /// The session's building baseline cannot be advanced by change lists.
    pub rebuild: bool,
}

type BuildingMap = BTreeMap<EntityId, GameplayBuildingState>;

/// How a viewer's known buildings differ from last tick.
pub(super) enum Buildings {
    /// Every known building, with owned plans separate when a no-fog map is shared.
    Full(Arc<BuildingMap>, BuildingMap),
    /// Only buildings whose memory changed (`None` once forgotten), by id.
    Changes(Vec<(EntityId, Option<GameplayBuildingState>)>),
}

/// Everything one player's sessions need, built once per tick however many
/// sessions look through that player.
pub(super) struct ViewerState {
    pub players: BTreeMap<PlayerId, GameplayPlayerState>,
    pub buildings: Buildings,
    pub vision: u64,
    pub land: Option<Arc<aoe_simulation::LandControl>>,
}

pub(super) struct SessionBuild {
    pub session_id: u64,
    pub revision: u64,
    pub viewer: PlayerId,
    /// Slots of the units in view, by id; `None` when over the entity limit.
    pub units: Option<Vec<u32>>,
    pub fog: Option<(FogState, u64)>,
    pub animals: Vec<AnimalState>,
    pub relics: Option<aoe_protocol::RelicView>,
    pub diplomacy: Option<Option<aoe_protocol::DiplomacyView>>,
    pub projectiles: Vec<ProjectileState>,
    pub move_queues: Vec<aoe_protocol::MoveQueue>,
    pub office_zones: super::deliver::OfficeZones,
    pub alerts: Option<super::deliver::Alerts>,
}

pub(super) struct Built {
    #[cfg(test)]
    workers: Vec<std::thread::ThreadId>,
    pub tick: Tick,
    pub fog_disabled: bool,
    pub frame: Arc<UnitFrame>,
    pub viewers: BTreeMap<PlayerId, ViewerState>,
    pub sessions: Vec<SessionBuild>,
    /// Wall stages: viewers, frame and nearby (the join's branches), then the
    /// sessions pass, then the seats' observations.
    pub phases: [std::time::Duration; 5],
    /// The sessions pass as Rust seats, humans, ordinary AIs: the sessions
    /// built of each kind, and (in a split run only) the time of each pass.
    pub kind_counts: [usize; 3],
    pub kind_phases: [std::time::Duration; 3],
}

fn viewer_states(
    world: &GameWorld,
    views: &[View],
    changes: &BTreeMap<PlayerId, BTreeSet<EntityId>>,
) -> BTreeMap<PlayerId, ViewerState> {
    let mut rebuild = BTreeMap::<PlayerId, bool>::new();
    for view in views {
        *rebuild.entry(view.viewer).or_default() |=
            view.rebuild || view.fog_disabled != Some(world.fog_disabled());
    }
    // A viewer only Rust seats look through is never sent a land report.
    let mut seats = BTreeMap::<PlayerId, bool>::new();
    for view in views {
        *seats.entry(view.viewer).or_insert(true) &= view.watch_towns;
    }
    let mut private: BTreeMap<PlayerId, BuildingMap> = BTreeMap::new();
    let public = (!rebuild.is_empty() && world.fog_disabled()).then(|| {
        let mut public = BuildingMap::new();
        for b in world.buildings() {
            let wire = wire_building_state(&b, None);
            if b.is_unstarted() {
                private.entry(b.player).or_default().insert(b.id, wire);
            } else {
                public.insert(b.id, wire);
            }
        }
        Arc::new(public)
    });
    // Each viewer's land report is rastered once a second as before, but
    // viewers take turns: a hundred rasters no longer land on one tick.
    let tick = world.tick().0;
    // On an even tick, so a viewer seen every `AI_VIEW_TICKS` gets it too.
    let land_tick = |viewer: PlayerId| (tick + 2 * u64::from(viewer.0)).is_multiple_of(LAND_TICKS);
    let rebuild = rebuild.into_iter().collect::<Vec<_>>();
    // Each viewer's state reads only the world, so viewers are built in
    // parallel.
    rebuild
        .par_iter()
        .with_min_len(VIEWERS_PER_TASK)
        .map(|&(viewer, rebuild)| {
            let state = viewer_state(
                world,
                viewer,
                rebuild,
                changes,
                public.as_ref(),
                private.get(&viewer),
                !seats.get(&viewer).copied().unwrap_or(false) && (land_tick(viewer) || rebuild),
            );
            (viewer, state)
        })
        .collect::<Vec<_>>()
        .into_iter()
        .collect()
}

/// Ticks between two land reports of one viewer.
const LAND_TICKS: u64 = 20;
/// Viewers one worker task builds at least; a tick usually has few rebuilds,
/// so small tasks would cost more to schedule than to run.
const VIEWERS_PER_TASK: usize = 4;
/// Sessions one worker task builds at least.
const SESSIONS_PER_TASK: usize = 2;

fn viewer_state(
    world: &GameWorld,
    viewer: PlayerId,
    rebuild: bool,
    changes: &BTreeMap<PlayerId, BTreeSet<EntityId>>,
    public: Option<&Arc<BuildingMap>>,
    private: Option<&BuildingMap>,
    land_due: bool,
) -> ViewerState {
    let players = economy::player(world, viewer)
        .map(|state| (state.player, state))
        .into_iter()
        .collect();
    let buildings = if let Some(public) = public {
        Buildings::Full(public.clone(), private.cloned().unwrap_or_default())
    } else if rebuild {
        Buildings::Full(
            Arc::new(economy::buildings(world, viewer)),
            BuildingMap::new(),
        )
    } else {
        Buildings::Changes(
            changes
                .get(&viewer)
                .into_iter()
                .flatten()
                .map(|id| {
                    let known = world.remembered_building(viewer, *id);
                    (*id, known.map(|b| wire_building_state(b, Some(viewer))))
                })
                .collect(),
        )
    };
    ViewerState {
        players,
        land: land_due.then(|| world.land_control(viewer)),
        buildings,
        vision: world.player_vision_revision(viewer),
    }
}

fn build_session(
    world: &GameWorld,
    frame: &UnitFrame,
    viewers: &BTreeMap<PlayerId, ViewerState>,
    view: &View,
    nearby: &Nearby,
    waypoints: bool,
    (scratch, near): &mut (Scratch, Vec<u32>),
) -> Option<SessionBuild> {
    let Subscription {
        revision, region, ..
    } = view.subscription;
    let vision = viewers.get(&view.viewer)?.vision;
    let tick = world.tick();
    // An AI gets a changed fog view at most once a second. A view whose
    // region and overview did not change since the held one would equal it
    // (and not be sent), so it is not rebuilt.
    let mode_changed = view.fog_disabled != Some(world.fog_disabled());
    let fog = (mode_changed
        || (view.vision != Some(vision)
            && (view.vision.is_none()
                || !view.ai
                || view.watch_towns
                || tick.0.is_multiple_of(AI_FOG_TICKS))
            && view
                .vision
                .is_none_or(|held| world.fog_changed_since(view.viewer, region, held))))
    .then(|| {
        (
            super::fog::state(world, view.viewer, revision, region),
            vision,
        )
    });
    let lens = Lens {
        viewer: view.viewer,
        primary: view.primary,
        region,
        watch_towns: view.watch_towns,
    };
    let slots = frame.current(world, &lens, scratch);
    // The frame already holds each unit's owner and health this tick, so
    // only the viewer's living units are looked up in the world.
    let move_queues = if waypoints {
        destinations(
            world,
            slots
                .iter()
                .map(|slot| frame.state(*slot))
                .filter(|state| state.player == view.viewer && state.hp > 0)
                .map(|state| state.id),
        )
    } else {
        Vec::new()
    };
    Some(SessionBuild {
        session_id: view.session_id,
        revision,
        viewer: view.viewer,
        units: (slots.len() <= aoe_protocol::MAX_SUBSCRIBED_UNITS).then_some(slots),
        fog,
        animals: super::wildlife::animals_from(
            world,
            nearby.animals(region, view.viewer, near),
            region,
            view.viewer,
        ),
        diplomacy: None,
        relics: super::relics::view(
            world,
            view.viewer,
            revision,
            region,
            nearby.relics(region, view.viewer, near),
        ),
        projectiles: {
            let candidates = nearby.projectiles(region, near);
            super::wildlife::projectiles_from(world, candidates, region, view.viewer)
        },
        move_queues,
        office_zones: super::deliver::office_zone_view(world, view.viewer, view.ai),
        alerts: super::deliver::alerts_view(world, view.viewer, view.ai),
    })
}

pub(super) fn move_queues(
    world: &GameWorld,
    viewer: PlayerId,
    ids: impl Iterator<Item = EntityId>,
) -> Vec<aoe_protocol::MoveQueue> {
    destinations(
        world,
        ids.filter(|id| {
            world
                .unit(*id)
                .is_some_and(|u| u.player == viewer && u.hp > 0)
        }),
    )
}

/// The queued destinations of units already known to belong to the viewer.
fn destinations(
    world: &GameWorld,
    ids: impl Iterator<Item = EntityId>,
) -> Vec<aoe_protocol::MoveQueue> {
    ids.filter_map(|entity_id| {
        let markers = world.movement_waypoints(entity_id);
        if markers.is_empty() {
            return None;
        }
        let mut attack_move_mask = 0;
        let mut destinations = Vec::with_capacity(markers.len());
        let mut order_ids = Vec::with_capacity(markers.len());
        for (index, marker) in markers.into_iter().enumerate() {
            if marker.attack_move {
                attack_move_mask |= 1_u16.checked_shl(index as u32).unwrap_or(0);
            }
            destinations.push(marker.position);
            order_ids.push(marker.order_id);
        }
        Some(aoe_protocol::MoveQueue {
            entity_id,
            destinations,
            attack_move_mask,
            order_ids,
        })
    })
    .collect()
}

/// Reads `world` once and builds every session's view, on as many threads as
/// there is work for.
pub(super) fn build(
    world: &GameWorld,
    slots: &[super::Slot],
    views: &[View],
    changes: &BTreeMap<PlayerId, BTreeSet<EntityId>>,
    (previous, generation): (Option<Arc<UnitFrame>>, u64),
) -> Option<Built> {
    let last = (previous, generation);
    build_passes(world, slots, views, changes, last, &BTreeMap::new(), false)
}

/// `build`, with the sessions pass optionally run as three sequential passes
/// (Rust seats, humans, ordinary AIs), each timed. The sessions come out in
/// view order either way.
pub(super) fn build_passes(
    world: &GameWorld,
    slots: &[super::Slot],
    views: &[View],
    changes: &BTreeMap<PlayerId, BTreeSet<EntityId>>,
    (previous, generation): (Option<Arc<UnitFrame>>, u64),
    seats: &BTreeMap<u64, observation::Seat>,
    split: bool,
) -> Option<Built> {
    let started = std::time::Instant::now();
    let threads = rayon::current_num_threads().min(8);
    let previous = previous.and_then(|frame| Arc::try_unwrap(frame).ok());
    // Viewer states, the unit frame and the wildlife buckets each only read
    // the world, so they are built side by side.
    let ((viewers, viewers_took), ((frame, frame_took), (nearby, nearby_took))) = rayon::join(
        || {
            let started = std::time::Instant::now();
            (viewer_states(world, views, changes), started.elapsed())
        },
        || {
            rayon::join(
                || {
                    let started = std::time::Instant::now();
                    let frame = UnitFrame::build(world, threads, generation, previous);
                    (frame, started.elapsed())
                },
                || {
                    let started = std::time::Instant::now();
                    (Nearby::new(world), started.elapsed())
                },
            )
        },
    );
    let frame = frame?;
    #[cfg(test)]
    frame.assert_matches_world(world);
    let frame_done = started.elapsed();
    #[cfg(test)]
    let workers = std::sync::Mutex::new(Vec::new());
    let scratch = || {
        #[cfg(test)]
        workers.lock().unwrap().push(std::thread::current().id());
        (Scratch::default(), Vec::new())
    };
    let diplomacy_due = world
        .tick()
        .0
        .is_multiple_of(u64::from((world.config().tick_hz / 4).max(1)));
    let scores = (diplomacy_due && views.iter().any(|view| !view.ai))
        .then(|| super::diplomacy::scores::Scores::new(world, slots));
    let one = |scratch: &mut (Scratch, Vec<u32>), view: &View| {
        // Recurring Rust decisions do not read waypoint markers. First looks
        // and connected clients still get their complete private queues.
        let waypoints = !seats.contains_key(&view.session_id);
        let mut built = build_session(world, &frame, &viewers, view, &nearby, waypoints, scratch)?;
        if diplomacy_due {
            built.diplomacy = Some(super::diplomacy::view(
                world,
                slots,
                view.viewer,
                view.subscription.revision,
                view.ai,
                scores.as_ref().filter(|_| !view.ai),
            ));
        }
        Some(built)
    };
    // Sessions differ widely in cost (a crowded camera against an idle AI),
    // so they are stolen a few at a time rather than split into fixed parts.
    let pass = |part: &[(usize, &View)]| -> Vec<(usize, SessionBuild)> {
        if threads <= 1 || part.len() < 2 * SESSIONS_PER_TASK {
            let mut scratch = scratch();
            part.iter()
                .filter_map(|&(at, view)| one(&mut scratch, view).map(|built| (at, built)))
                .collect()
        } else {
            part.par_iter()
                .with_min_len(SESSIONS_PER_TASK)
                .map_init(&scratch, |scratch, &(at, view)| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(scratch, view)))
                        .ok()
                        .flatten()
                        .map(|built| (at, built))
                })
                .collect::<Vec<_>>()
                .into_iter()
                .flatten()
                .collect()
        }
    };
    let mut kinds: [Vec<(usize, &View)>; 3] = Default::default();
    for (at, view) in views.iter().enumerate() {
        let kind = if view.watch_towns {
            0
        } else if view.ai {
            2
        } else {
            1
        };
        kinds[kind].push((at, view));
    }
    let kind_counts = kinds.each_ref().map(Vec::len);
    let mut kind_phases = [std::time::Duration::ZERO; 3];
    let sessions: Vec<(usize, SessionBuild)> = if split {
        let mut sessions = Vec::new();
        for (part, took) in kinds.iter().zip(&mut kind_phases) {
            let started = std::time::Instant::now();
            sessions.extend(pass(part));
            *took = started.elapsed();
        }
        sessions.sort_by_key(|(at, _)| *at);
        sessions
    } else {
        let all: Vec<(usize, &View)> = views.iter().enumerate().collect();
        pass(&all)
    };
    let sessions = sessions.into_iter().map(|(_, built)| built).collect();
    let done = started.elapsed();
    let built = Built {
        #[cfg(test)]
        workers: workers.into_inner().unwrap(),
        tick: world.tick(),
        fog_disabled: world.fog_disabled(),
        frame: Arc::new(frame),
        viewers,
        sessions,
        phases: [
            viewers_took,
            frame_took,
            nearby_took,
            done - frame_done,
            std::time::Duration::ZERO,
        ],
        kind_counts,
        kind_phases,
    };
    tracing::trace!(
        slowest = built.slowest_join_branch(),
        kinds = ?built.kind_counts,
        "fan-out join"
    );
    Some(built)
}

#[path = "fanout/defence.rs"]
pub(super) mod defence;

#[path = "fanout/nearby.rs"]
mod nearby;
#[path = "fanout/observation.rs"]
pub(super) mod observation;
#[path = "fanout/stages.rs"]
mod stages;
#[path = "fanout/subscription.rs"]
pub(super) mod subscription;
#[path = "fanout/tests.rs"]
#[cfg(test)]
mod tests;

#[cfg(any(test, feature = "bench-fixtures"))]
#[path = "fanout/benchmark.rs"]
mod benchmark;

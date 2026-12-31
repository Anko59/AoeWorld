//! Building every session's view of one tick from a single read of the world.
//! Nothing here touches session state, so it runs on worker threads while the
//! world is only read; `deliver` then diffs and sends under the session lock.
use super::Subscription;
#[cfg(test)]
use super::economy;
use super::frame::{Lens, Scratch, UnitFrame};
use super::sight::Sight;
use aoe_core::{EntityId, PlayerId, Tick};
use aoe_protocol::{
    AnimalState, FogState, GameplayBuildingState, GameplayPlayerState, ProjectileState,
};
use aoe_simulation::{GameWorld, IdList};
use nearby::Nearby;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;
use viewers::viewer_states;

/// Idle AI sessions still hear the clock this often (in ticks).
pub(super) const AI_HEARTBEAT_TICKS: u64 = 10;
/// Normal minimum interval between AI fog updates, in ticks.
pub(super) const AI_FOG_TICKS: u64 = 20;

/// A subscribed session's inputs to one tick, copied out of the session lock.
pub(super) struct View {
    pub session_id: u64,
    pub subscription: Subscription,
    pub vision: Option<u64>,
    pub met_count: usize,
    /// Whether the fog the session holds is off; `None` before its first.
    pub fog_disabled: Option<bool>,
    /// The session sees the whole live world.
    pub everything: bool,
    pub viewer: PlayerId,
    pub primary: EntityId,
    pub ai: bool,
    pub watch_towns: bool,
    /// The session's building baseline cannot be advanced by change lists.
    pub rebuild: bool,
}

impl View {
    pub(super) fn sight(&self, world: &GameWorld) -> Sight {
        Sight::of(world, self.viewer, self.everything)
    }
}

/// The buildings that changed since the last fan-out: what each player
/// remembers, and for viewers that see everything, any building.
#[derive(Default)]
pub(super) struct Changed {
    pub known: BTreeMap<PlayerId, IdList>,
    pub all: IdList,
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
    pub minimap: Option<aoe_protocol::GameplayServerMessage>,
    pub land: Option<Arc<aoe_simulation::LandControl>>,
}

pub(super) struct SessionBuild {
    pub session_id: u64,
    pub revision: u64,
    pub viewer: PlayerId,
    pub sight: Sight,
    /// What the session asked for, whether or not the scenario has fog.
    pub everything: bool,
    /// Slots of the units in view, by id; `None` when over the entity limit.
    pub units: Option<Vec<u32>>,
    pub fog: Option<(FogState, u64)>,
    pub animals: Vec<AnimalState>,
    pub relics: Option<aoe_protocol::RelicView>,
    pub diplomacy: Option<Option<aoe_protocol::DiplomacyView>>,
    /// The player's own war camps; none for an AI seat.
    pub camps: Option<Arc<aoe_core::Camps>>,
    /// The player's open orders to raise an army.
    pub armies: aoe_core::ArmyReports,
    pub projectiles: Vec<ProjectileState>,
    pub move_queues: Arc<Vec<aoe_protocol::MoveQueue>>,
    pub office_zones: super::deliver::OfficeZones,
    pub alerts: Option<super::deliver::Alerts>,
}

pub(super) struct Built {
    #[cfg(test)]
    workers: Vec<std::thread::ThreadId>,
    pub tick: Tick,
    pub frame: Arc<UnitFrame>,
    pub viewers: BTreeMap<Sight, ViewerState>,
    pub sessions: Vec<SessionBuild>,
    /// Wall stages: viewers, frame and nearby (the join's branches), then the
    /// sessions pass, then the seats' observations.
    pub phases: [std::time::Duration; 5],
}

/// Sessions one worker task builds at least.
const SESSIONS_PER_TASK: usize = 2;

fn build_session(
    world: &GameWorld,
    frame: &UnitFrame,
    viewers: &BTreeMap<Sight, ViewerState>,
    view: &View,
    nearby: &Nearby,
    waypoints: bool,
    (scratch, near): &mut (Scratch, Vec<u32>),
) -> Option<SessionBuild> {
    let Subscription {
        revision, region, ..
    } = view.subscription;
    let sight = view.sight(world);
    let vision = viewers.get(&sight)?.vision;
    let tick = world.tick();
    // AI fog normally refreshes at most once a second. A view whose
    // region and overview did not change since the held one would equal it
    // (and not be sent), so it is not rebuilt.
    let mode_changed = view.fog_disabled != Some(sight.all);
    let fog = (mode_changed
        || (view.vision != Some(vision)
            && (view.vision.is_none()
                || !view.ai
                || view.watch_towns
                || tick.0.is_multiple_of(AI_FOG_TICKS))
            && view.vision.is_none_or(|held| {
                !sight.all && world.fog_changed_since(view.viewer, region, held)
            })))
    .then(|| (super::fog::state(world, sight, revision, region), vision));
    let lens = Lens {
        viewer: view.viewer,
        everything: sight.all,
        primary: view.primary,
        region,
        watch_towns: view.watch_towns,
    };
    let mut slots = frame.current(world, &lens, scratch);
    // A computer player is not told of its own deserters: they are no longer
    // its soldiers. A person still watches them walk away.
    if view.ai {
        slots.retain(|&slot| {
            let unit = frame.state(slot);
            unit.player != view.viewer || !world.is_deserter(unit.id)
        });
    }
    // The frame already holds each unit's owner and health this tick, so
    // only the viewer's living units are looked up in the world.
    let move_queues = if waypoints {
        let part = |slots: &[u32]| {
            let ids = slots
                .iter()
                .map(|&s| frame.state(s))
                .filter(|u| u.player == view.viewer && u.hp > 0)
                .map(|u| u.id);
            queues::destinations(world, ids)
        };
        if slots.len() < 1024 {
            part(&slots)
        } else {
            aoe_simulation::workers::collect(slots.par_chunks(384).map(part), 1)
                .into_iter()
                .flatten()
                .collect()
        }
    } else {
        Vec::new()
    };
    Some(SessionBuild {
        session_id: view.session_id,
        revision,
        viewer: view.viewer,
        sight,
        everything: view.everything,
        units: sendable(slots),
        fog,
        animals: super::wildlife::animals_from(
            world,
            nearby.animals(region, view.viewer, near),
            region,
            sight,
        ),
        diplomacy: None,
        camps: (!view.ai).then(|| world.camps(view.viewer)).flatten(),
        armies: world.army_orders(view.viewer),
        relics: super::relics::view(
            world,
            sight,
            revision,
            region,
            nearby.relics(region, view.viewer, near),
        ),
        projectiles: {
            let candidates = nearby.projectiles(region, near);
            super::wildlife::projectiles_from(world, candidates, region, sight)
        },
        move_queues: Arc::new(move_queues),
        office_zones: super::deliver::office_zone_view(world, view.viewer, view.ai),
        alerts: super::deliver::alerts_view(world, view.viewer, view.ai),
    })
}

/// The slots of a view, unless they are more units than a message holds.
fn sendable(slots: Vec<u32>) -> Option<Vec<u32>> {
    (slots.len() <= aoe_protocol::MAX_SUBSCRIBED_UNITS).then_some(slots)
}

/// What the viewers of `views` know now, outside a tick.
pub(super) fn viewers_of(world: &GameWorld, views: &[View]) -> BTreeMap<Sight, ViewerState> {
    viewer_states(world, views, &Changed::default())
}

/// Reads `world` once and builds every session's view, on as many threads as
/// there is work for.
pub(super) fn build(
    world: &GameWorld,
    slots: &[super::Slot],
    views: &[View],
    changes: &Changed,
    (previous, generation): (Option<Arc<UnitFrame>>, u64),
) -> Option<Built> {
    let last = (previous, generation);
    build_for_seats(world, slots, views, changes, last, &BTreeMap::new())
}

/// `build`, for a tick whose computer seats are already playing: their views
/// carry no waypoint markers. The sessions come out in view order.
pub(super) fn build_for_seats(
    world: &GameWorld,
    slots: &[super::Slot],
    views: &[View],
    changes: &Changed,
    (previous, generation): (Option<Arc<UnitFrame>>, u64),
    seats: &BTreeMap<u64, observation::Seat>,
) -> Option<Built> {
    let started = std::time::Instant::now();
    let threads = aoe_simulation::workers::width().min(8);
    let previous = previous.and_then(|frame| Arc::try_unwrap(frame).ok());
    // Viewer states, the unit frame and the wildlife buckets each only read
    // the world, so they are built side by side.
    let convert = if previous.is_some() {
        world.unit_changes().len()
    } else {
        world.units().len()
    };
    let sparse = world.animals().size_hint().0 + world.projectiles().size_hint().0;
    let ((viewers, viewers_took), ((frame, frame_took), (nearby, nearby_took))) =
        aoe_simulation::workers::join(
            !views.is_empty() && (views.len() >= 4 || convert >= 256 || sparse >= 128),
            || {
                let started = std::time::Instant::now();
                (viewer_states(world, views, changes), started.elapsed())
            },
            || {
                aoe_simulation::workers::join(
                    sparse >= 128 && convert >= 128,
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
    // A sighting opens diplomacy in the same tick as the unit appears.
    let due =
        |view: &View| diplomacy_due || (!view.ai && view.met_count != world.met_count(view.viewer));
    let scores = views
        .iter()
        .any(|view| !view.ai && due(view))
        .then(|| super::diplomacy::scores::Scores::new(world, slots));
    let one = |scratch: &mut (Scratch, Vec<u32>), view: &View| {
        // Recurring Rust decisions do not read waypoint markers. First looks
        // and connected clients still get their complete private queues.
        let waypoints = !seats.contains_key(&view.session_id);
        let mut built = build_session(world, &frame, &viewers, view, &nearby, waypoints, scratch)?;
        if due(view) {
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
    // so a participant that finishes early can take another small batch.
    let sessions: Vec<SessionBuild> = if threads <= 1 || views.len() < 2 * SESSIONS_PER_TASK {
        let mut scratch = scratch();
        views
            .iter()
            .filter_map(|view| one(&mut scratch, view))
            .collect()
    } else {
        aoe_simulation::workers::collect(
            views.par_iter().map_init(&scratch, |scratch, view| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(scratch, view)))
                    .ok()
                    .flatten()
            }),
            SESSIONS_PER_TASK,
        )
        .into_iter()
        .flatten()
        .collect()
    };
    let done = started.elapsed();
    let built = Built {
        #[cfg(test)]
        workers: workers.into_inner().unwrap(),
        tick: world.tick(),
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
    };
    tracing::trace!(slowest = built.slowest_join_branch(), "fan-out join");
    Some(built)
}

#[path = "fanout/defence.rs"]
pub(super) mod defence;
#[path = "fanout/moved.rs"]
mod moved;
#[path = "fanout/nearby.rs"]
mod nearby;
#[path = "fanout/observation.rs"]
pub(super) mod observation;
#[path = "fanout/queues.rs"]
mod queues;
#[cfg(test)]
pub(super) use queues::move_queues;
pub(super) use queues::whole_units;
#[path = "fanout/stages.rs"]
mod stages;
#[path = "fanout/subscription.rs"]
pub(super) mod subscription;
#[path = "fanout/tests.rs"]
#[cfg(test)]
mod tests;
#[path = "fanout/viewers.rs"]
mod viewers;

#[cfg(any(test, feature = "bench-fixtures"))]
#[path = "fanout/benchmark.rs"]
mod benchmark;

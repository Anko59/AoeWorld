//! A realm's observation: what one fog-filtered view of a tick holds, taken
//! whole for a seat that reads the world in process instead of receiving
//! frames (docs/hierarchy/spec.md section 7). It is made from the same built
//! view a session's frame is diffed from, so both see the same world.
use super::nearby::PublicBuildings;
use super::{Buildings, Built, SessionBuild};
use crate::gameplay::sight::Sight;
use crate::gameplay::{GameplayService, Slot};
use aoe_core::TileRect;
use aoe_protocol::ResourceAmount;
use aoe_sdk::{Observation, ResourceObservation};
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The observation of `build`'s viewer, or `None` when its view was over the
/// entity limit.
fn from_build<'a>(
    world: &GameWorld,
    slots: &[Slot],
    built: &'a Built,
    shared: Option<&OnceLock<PublicBuildings<'a>>>,
    build: SessionBuild,
    region: TileRect,
) -> Option<Observation> {
    let viewer = built.viewers.get(&build.sight)?;
    let units = build
        .units
        .as_ref()?
        .iter()
        .map(|slot| built.frame.state(*slot).for_viewer(build.viewer))
        .collect();
    // An AI sees the buildings it remembers; with fog off, those in its view.
    let in_view = |state: &aoe_protocol::GameplayBuildingState| {
        !build.sight.all
            || crate::gameplay::economy::building_in_camera(state, build.viewer, region)
    };
    let (mut buildings, building_removals, buildings_full) = match &viewer.buildings {
        Buildings::Full(known, private) => {
            let mut visible = match shared {
                Some(index) => index
                    .get_or_init(|| PublicBuildings::new(known))
                    .visible(build.viewer, region),
                None => known
                    .values()
                    .filter(|state| in_view(state))
                    .cloned()
                    .collect(),
            };
            visible.extend(private.values().filter(|state| in_view(state)).cloned());
            (visible, Vec::new(), true)
        }
        Buildings::Changes(changes) => (
            changes
                .iter()
                .filter_map(|(_, state)| state.clone())
                .collect(),
            changes
                .iter()
                .filter(|(_, state)| state.is_none())
                .map(|(id, _)| *id)
                .collect(),
            false,
        ),
    };
    buildings.sort_unstable_by_key(|state| state.id);
    let diplomacy =
        crate::gameplay::diplomacy::view(world, slots, build.viewer, build.revision, true, None);
    Some(Observation {
        revision: build.revision,
        tick: built.tick,
        units,
        buildings,
        buildings_full,
        building_removals,
        players: viewer.players.values().cloned().collect(),
        move_queues: std::sync::Arc::unwrap_or_clone(build.move_queues),
        animals: build.animals,
        projectiles: build.projectiles,
        relics: build.relics,
        diplomacy,
        fog: build.fog.map(|(fog, _)| fog),
        // Attach amounts only after the unit limit has accepted this view.
        resources: None,
    })
}

fn snapshot(world: &GameWorld, viewer: aoe_core::PlayerId) -> Option<ResourceObservation> {
    world.resource_revision()?;
    Some(ResourceObservation::snapshot(
        world.known_resource_amounts(viewer),
    ))
}

/// The resource revision and the viewer's vision revision an amounts list is of.
fn resource_marks(world: &GameWorld, vision: u64) -> Option<(u64, u64)> {
    world.resource_revision().map(|revision| (revision, vision))
}

/// What the tick keeps of one Rust seat's observation besides its content.
pub(in crate::gameplay) struct Taken {
    pub session: u64,
    pub observation: Observation,
    /// The vision revision the observation's fog is of.
    pub vision: u64,
    /// The resource and vision revisions its amounts are of.
    pub resources: Option<(u64, u64)>,
    /// Every amount the realm knows, when this observation looked at them.
    pub known: Option<Vec<ResourceAmount>>,
}

/// What a Rust seat holds already: its region and the marks of its amounts.
pub(in crate::gameplay) struct Seat {
    pub region: TileRect,
    pub resources: Option<(u64, u64)>,
    /// The amounts it holds, by id, when `resources` is set.
    pub resident: std::sync::Arc<Vec<ResourceAmount>>,
}

/// Takes the Rust seats' builds out of `built`, so they are not delivered as
/// frames, and turns each into its observation.
pub(in crate::gameplay) fn take_observations(
    world: &GameWorld,
    slots: &[Slot],
    built: &mut Built,
    seats: &BTreeMap<u64, Seat>,
) -> Vec<Taken> {
    use rayon::prelude::*;
    let started = std::time::Instant::now();
    let (own, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut built.sessions)
        .into_iter()
        .partition(|build| seats.contains_key(&build.session_id));
    built.sessions = rest;
    // Fog off makes the amounts public. Build both SDK indexes once per
    // batch and forget private baselines so fog returning sends a full view.
    let public = OnceLock::new();
    // Only fog-off viewers share the same public building map. Keep
    // private foundations separate and skip indexing a single camera.
    let index = OnceLock::new();
    let shared = (own.len() > 1 && own.iter().all(|build| build.sight.all)).then_some(&index);
    let taken: Vec<Taken> = own
        .into_par_iter()
        .filter_map(|build| {
            let session = build.session_id;
            let seat = seats.get(&session)?;
            let vision = built.viewers.get(&build.sight)?.vision;
            let Sight {
                player: viewer,
                all,
            } = build.sight;
            let mut observation = from_build(world, slots, built, shared, build, seat.region)?;
            let marks = resource_marks(world, vision);
            let (resources, known) = if all {
                let shared = public.get_or_init(|| snapshot(world, viewer));
                (shared.clone(), Some(Vec::new()))
            } else if marks == seat.resources {
                (None, None)
            } else {
                let known = world
                    .known_resource_amounts(viewer)
                    .into_iter()
                    .map(|(id, remaining)| ResourceAmount { id, remaining })
                    .collect::<Vec<_>>();
                let update = if seat.resources.is_some() {
                    ResourceObservation::Changes(crate::gameplay::resources::changed_amounts(
                        &seat.resident,
                        &known,
                    ))
                } else {
                    ResourceObservation::snapshot(known.iter().map(|a| (a.id, a.remaining)))
                };
                (Some(update), Some(known))
            };
            observation.resources = resources;
            Some(Taken {
                session,
                observation,
                vision,
                resources: if all { None } else { marks },
                known,
            })
        })
        .collect();
    built.phases[4] = started.elapsed();
    taken
}

impl GameplayService {
    /// The observation of one session's realm at the current tick, built from
    /// the session's own subscription. It builds the whole unit frame, so it
    /// is for a seat taking its first look, not for every tick.
    pub async fn observe_seat(&self, session: u64) -> Option<Observation> {
        let view = {
            let sessions = self.sessions.lock().await;
            let held = sessions.get(&session)?;
            super::super::tick::view(session, held).map(|view| super::View {
                vision: None,
                fog_disabled: None,
                ai: true,
                rebuild: true,
                ..view
            })?
        };
        let region = view.subscription.region;
        let world = self.world.clone().read_owned().await;
        let slots = self.slots.clone();
        tokio::task::spawn_blocking(move || {
            let mut built = super::build(
                &world,
                &slots,
                &[view],
                &super::Changed::default(),
                (None, 0),
            )?;
            let build = built.sessions.pop()?;
            let viewer = build.viewer;
            let mut observation = from_build(&world, &slots, &built, None, build, region)?;
            observation.resources = snapshot(&world, viewer);
            Some(observation)
        })
        .await
        .ok()
        .flatten()
    }
}

/// A built seat's marks: its fog's vision, its amounts' revisions, the fog tick
/// and the amounts it was told.
pub(in crate::gameplay) type Marks = (
    u64,
    Option<(u64, u64)>,
    Option<aoe_core::Tick>,
    Option<Vec<aoe_protocol::ResourceAmount>>,
);

/// Ticks between two decisions of a Rust seat, and so between its observations.
pub(crate) fn observation_period(tick_hz: u32, decision_hz: f64) -> u64 {
    ((f64::from(tick_hz) / decision_hz.max(0.05)).round() as u64).max(1)
}

/// Whether a Rust seat's session decides on world tick `tick`.
pub(crate) fn observation_due(tick: u64, session: u64, period: u64) -> bool {
    (tick + session).is_multiple_of(period)
}

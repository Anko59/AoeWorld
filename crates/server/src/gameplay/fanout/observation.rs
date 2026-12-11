//! A realm's observation: what one fog-filtered view of a tick holds, taken
//! whole for a seat that reads the world in process instead of receiving
//! frames (docs/hierarchy/spec.md section 7). It is made from the same built
//! view a session's frame is diffed from, so both see the same world.
use super::{Buildings, Built, SessionBuild};
use crate::gameplay::{GameplayService, Slot};
use aoe_core::TileRect;
use aoe_protocol::ResourceAmount;
use aoe_sdk::Observation;
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

/// The observation of `build`'s viewer, or `None` when its view was over the
/// entity limit.
pub(in crate::gameplay) fn from_build(
    world: &GameWorld,
    slots: &[Slot],
    built: &Built,
    build: &SessionBuild,
    region: TileRect,
    held: Option<(u64, u64)>,
) -> Option<Observation> {
    let viewer = built.viewers.get(&build.viewer)?;
    let units = build
        .units
        .as_ref()?
        .iter()
        .map(|slot| built.frame.state(*slot).for_viewer(build.viewer))
        .collect();
    // An AI sees the buildings it remembers; with fog off, those in its view.
    let in_view = |state: &aoe_protocol::GameplayBuildingState| {
        !built.fog_disabled
            || crate::gameplay::economy::building_in_camera(state, build.viewer, region)
    };
    let (mut buildings, building_removals, buildings_full) = match &viewer.buildings {
        Buildings::Full(known, private) => (
            private
                .values()
                .chain(known.values())
                .filter(|state| in_view(state))
                .cloned()
                .collect::<Vec<_>>(),
            Vec::new(),
            true,
        ),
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
        tick: built.tick,
        units,
        buildings,
        buildings_full,
        building_removals,
        players: viewer.players.values().cloned().collect(),
        move_queues: build.move_queues.clone(),
        animals: build.animals.clone(),
        projectiles: build.projectiles.clone(),
        relics: build.relics.clone(),
        diplomacy,
        fog: build.fog.as_ref().map(|(fog, _)| fog.clone()),
        // The amounts the realm knows change with its vision or a depletion.
        resources_full: true,
        resources: resource_marks(world, viewer.vision)
            .filter(|marks| Some(*marks) != held)
            .map(|_| {
                world
                    .known_resource_amounts(build.viewer)
                    .into_iter()
                    .map(|(id, remaining)| ResourceAmount { id, remaining })
                    .collect()
            }),
    })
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
    pub resident: Vec<ResourceAmount>,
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
    let taken: Vec<Taken> = own
        .par_iter()
        .filter_map(|build| {
            let seat = &seats[&build.session_id];
            let mut observation =
                from_build(world, slots, built, build, seat.region, seat.resources)?;
            let vision = built.viewers.get(&build.viewer)?.vision;
            // A seat that holds amounts is told only those that changed.
            let known = observation.resources.take();
            if let Some(known) = &known {
                if seat.resources.is_some() {
                    let changes = known
                        .iter()
                        .filter(|amount| {
                            seat.resident
                                .binary_search_by_key(&amount.id, |held| held.id)
                                .map_or(true, |at| seat.resident[at] != **amount)
                        })
                        .copied()
                        .collect();
                    observation.resources = Some(changes);
                    observation.resources_full = false;
                } else {
                    observation.resources = Some(known.clone());
                }
            }
            Some(Taken {
                session: build.session_id,
                observation,
                vision,
                resources: resource_marks(world, vision),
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
            let built = super::build(&world, &slots, &[view], &BTreeMap::new(), (None, 0))?;
            let build = built.sessions.first()?;
            from_build(&world, &slots, &built, build, region, None)
        })
        .await
        .ok()
        .flatten()
    }
}

/// A built seat's marks: its fog's vision, its amounts' revisions, the fog
/// and the amounts it was told.
pub(in crate::gameplay) type Marks = (
    u64,
    Option<(u64, u64)>,
    Option<aoe_protocol::FogState>,
    Option<Vec<aoe_protocol::ResourceAmount>>,
);

/// Ticks between two decisions of a Rust seat, and so between its observations.
pub(crate) fn observation_period(tick_hz: u32) -> u64 {
    static HZ: std::sync::LazyLock<f64> =
        std::sync::LazyLock::new(|| aoe_ai::Config::default().decision_hz.max(0.05));
    ((f64::from(tick_hz) / *HZ).round() as u64).max(1)
}

/// Whether a Rust seat's session decides on world tick `tick`.
pub(crate) fn observation_due(tick: u64, session: u64, period: u64) -> bool {
    (tick + session).is_multiple_of(period)
}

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
        resources: world.resource_revision().map(|_| {
            world
                .known_resource_amounts(build.viewer)
                .into_iter()
                .map(|(id, remaining)| ResourceAmount { id, remaining })
                .collect()
        }),
    })
}

/// Takes the Rust seats' builds out of `built`, so they are not delivered as
/// frames, and turns each into its observation. `regions` names the seats'
/// sessions and the regions they view.
pub(in crate::gameplay) fn take_observations(
    world: &GameWorld,
    slots: &[Slot],
    built: &mut Built,
    regions: &BTreeMap<u64, TileRect>,
) -> Vec<(u64, Observation)> {
    use rayon::prelude::*;
    let (seats, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut built.sessions)
        .into_iter()
        .partition(|build| regions.contains_key(&build.session_id));
    built.sessions = rest;
    seats
        .par_iter()
        .filter_map(|build| {
            let region = regions[&build.session_id];
            from_build(world, slots, built, build, region).map(|seen| (build.session_id, seen))
        })
        .collect()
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
            from_build(&world, &slots, &built, build, region)
        })
        .await
        .ok()
        .flatten()
    }
}

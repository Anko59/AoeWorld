//! A seat played inside the server reads one fog-filtered `Observation` per
//! decision instead of a stream of frames. It is the same data a session's
//! frames carry (own and visible units, known buildings, the economy, wildlife,
//! relics, diplomacy, the fog and the resource amounts it knows), taken whole
//! from the world frozen after a tick, so the server keeps no per-seat
//! baseline and queues no deltas. [`Mirror::observe`] folds it into the model
//! the way the frames would have been, so every query answers the same.
use crate::{events::Event, world::World};
use aoe_core::{EntityId, Tick};
use aoe_protocol::{
    AnimalState, DiplomacyView, FogState, GameplayBuildingState, GameplayPlayerState,
    GameplayServerMessage as M, GameplayUnitState, MoveQueue, ProjectileState, RelicView,
    ResourceAmount, ResourceState,
};
use std::collections::BTreeSet;

use super::Mirror;

/// What one realm sees at one tick. Lists are complete (not deltas); `None`
/// means the held value is still current.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Observation {
    pub tick: Tick,
    /// Own units and the units the realm sees, by id.
    pub units: Vec<GameplayUnitState>,
    /// Own and remembered buildings, by id: all of them when `buildings_full`,
    /// else only those changed since the seat's last observation.
    pub buildings: Vec<GameplayBuildingState>,
    pub buildings_full: bool,
    /// Buildings forgotten since then (only when not `buildings_full`).
    pub building_removals: Vec<EntityId>,
    pub players: Vec<GameplayPlayerState>,
    pub move_queues: Vec<MoveQueue>,
    pub animals: Vec<AnimalState>,
    pub projectiles: Vec<ProjectileState>,
    pub relics: Option<RelicView>,
    /// The stances worth telling; `None` when the realm has none.
    pub diplomacy: Option<DiplomacyView>,
    pub fog: Option<FogState>,
    /// Resource amounts: every one the realm knows when `resources_full`,
    /// else those changed since the seat's last observation.
    pub resources: Option<Vec<ResourceAmount>>,
    pub resources_full: bool,
}

impl Observation {
    /// Takes the building changes of `older`, an observation the seat never
    /// read, so that reading only this one still brings its mirror up to date.
    pub fn absorb(&mut self, older: Observation) {
        // What the newer left out because the seat held it is what the older
        // carried, and the seat never read the older.
        if self.fog.is_none() {
            self.fog = older.fog;
        }
        match (self.resources.take(), older.resources) {
            (Some(newer), _) if self.resources_full => self.resources = Some(newer),
            (newer, None) => self.resources = newer,
            (newer, Some(older_amounts)) => {
                let mut merged: std::collections::BTreeMap<u64, ResourceAmount> =
                    older_amounts.into_iter().map(|a| (a.id, a)).collect();
                merged.extend(newer.into_iter().flatten().map(|a| (a.id, a)));
                self.resources = Some(merged.into_values().collect());
                // Only a non-full newer reaches here: it is as full as the older.
                self.resources_full = older.resources_full;
            }
        }
        if self.buildings_full {
            return;
        }
        let mut merged: std::collections::BTreeMap<EntityId, GameplayBuildingState> =
            older.buildings.into_iter().map(|b| (b.id, b)).collect();
        let mut removed: BTreeSet<EntityId> = older.building_removals.into_iter().collect();
        for building in std::mem::take(&mut self.buildings) {
            removed.remove(&building.id);
            merged.insert(building.id, building);
        }
        for id in std::mem::take(&mut self.building_removals) {
            merged.remove(&id);
            removed.insert(id);
        }
        if older.buildings_full {
            self.buildings_full = true;
            removed.clear();
        }
        self.buildings = merged.into_values().collect();
        self.building_removals = removed.into_iter().collect();
    }
}

impl Mirror {
    /// Takes `observation` as the current state and reports what changed
    /// since the last one, as the same frames would have.
    pub fn observe(&mut self, mut observation: Observation) -> Vec<Event> {
        let world = &mut self.world;
        let revision = world.subscription;
        let tick = observation.tick;
        let mut events = Vec::new();
        let delta = world
            .snapshot_seen
            .then(|| tick_message(world, revision, tick, &observation));
        if let Some(mut fog) = observation.fog {
            fog.revision = revision;
            events.extend(world.apply(M::FogState(fog)));
        }
        if let Some(delta) = delta {
            events.extend(world.apply(delta));
        } else {
            let mut units = observation.units;
            units.sort_unstable_by_key(|unit| unit.id);
            events.extend(world.apply(M::Snapshot {
                revision,
                tick,
                units,
                players: observation.players,
                buildings: observation.buildings,
            }));
        }
        events.extend(world.apply(M::MoveQueues {
            revision,
            tick,
            queues: observation.move_queues,
        }));
        events.extend(world.apply(M::WildlifeState {
            revision,
            tick,
            animals: observation.animals,
        }));
        if observation.diplomacy.is_some() || world.diplomacy.is_some() {
            let mut view = observation.diplomacy.unwrap_or_default();
            view.revision = revision;
            view.viewer = world.me.unwrap_or(view.viewer);
            events.extend(world.apply(M::Diplomacy(view)));
        }
        // Frames name relics only once there is something to say; a realm
        // that sees none again hears an empty view.
        if observation.relics.is_some() || world.relics.is_some() {
            let mut relics = observation.relics.unwrap_or_default();
            relics.revision = revision;
            events.extend(world.apply(M::Relics(relics)));
        }
        events.extend(world.apply(M::Projectiles {
            revision,
            tick,
            projectiles: observation.projectiles,
        }));
        if let Some(changes) = observation.resources.take() {
            events.extend(world.apply(M::ResourceState(ResourceState {
                subscription_revision: revision,
                from_revision: (!observation.resources_full).then_some(0),
                revision: tick.0,
                changes,
                snapshot_page: None,
            })));
        }
        events
    }
}

/// The `Tick` frame that takes the model from what it holds to `observation`.
fn tick_message(world: &World, revision: u64, tick: Tick, observation: &Observation) -> M {
    let changed_units = observation
        .units
        .iter()
        .filter(|unit| world.units.get(&unit.id) != Some(unit))
        .copied()
        .collect();
    let kept: BTreeSet<EntityId> = observation.units.iter().map(|unit| unit.id).collect();
    let removals = world
        .units
        .keys()
        .filter(|id| !kept.contains(id))
        .copied()
        .collect();
    let changed_buildings = observation
        .buildings
        .iter()
        .filter(|building| world.buildings.get(&building.id) != Some(building))
        .cloned()
        .collect();
    let known: BTreeSet<EntityId> = observation.buildings.iter().map(|b| b.id).collect();
    let building_removals = if observation.buildings_full {
        world
            .buildings
            .keys()
            .filter(|id| !known.contains(id))
            .copied()
            .collect()
    } else {
        observation.building_removals.clone()
    };
    let changed_players = observation
        .players
        .iter()
        .filter(|player| Some(player.player) == world.me && world.economy.as_ref() != Some(player))
        .cloned()
        .collect();
    M::Tick {
        revision,
        tick,
        changed_units,
        removals,
        changed_players,
        changed_buildings,
        building_removals,
    }
}

//! What all sessions of one viewer share: its reports, buildings, map and land.
use super::super::economy::{self, wire_building_state};
use super::super::minimap;
use super::super::sight::Sight;
use super::{BuildingMap, Buildings, Changed, View, ViewerState};
use aoe_core::PlayerId;
use aoe_simulation::GameWorld;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) fn viewer_states(
    world: &GameWorld,
    views: &[View],
    changes: &Changed,
) -> BTreeMap<Sight, ViewerState> {
    let mut rebuild = BTreeMap::<Sight, bool>::new();
    let mut seats = BTreeMap::<Sight, bool>::new();
    let mut humans = BTreeSet::new();
    for view in views {
        let sight = view.sight(world);
        if !view.ai {
            humans.insert(sight);
        }
        *rebuild.entry(sight).or_default() |= view.rebuild || view.fog_disabled != Some(sight.all);
        *seats.entry(sight).or_insert(true) &= view.watch_towns;
    }
    let mut private: BTreeMap<PlayerId, BuildingMap> = BTreeMap::new();
    // One shared copy, and only when somebody who sees everything starts anew.
    let public = rebuild
        .iter()
        .any(|(sight, new)| sight.all && *new)
        .then(|| {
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
    let land_tick = |viewer: PlayerId| minimap::holdings_due(world.tick(), viewer);
    let rebuild = rebuild.into_iter().collect::<Vec<_>>();
    // Each viewer's state reads only the world, so viewers are built in
    // parallel.
    aoe_simulation::workers::collect(
        rebuild.par_iter().map(|&(sight, rebuild)| {
            let viewer = sight.player;
            let mut state = viewer_state(
                world,
                sight,
                rebuild,
                changes,
                public.as_ref().filter(|_| sight.all && rebuild),
                private.get(&viewer),
                !seats.get(&sight).copied().unwrap_or(false) && (land_tick(viewer) || rebuild),
            );
            if humans.contains(&sight) && minimap::map_due(world.tick(), viewer) {
                state.minimap = Some(minimap::overview(world, sight));
            }
            (sight, state)
        }),
        VIEWERS_PER_TASK,
    )
    .into_iter()
    .collect()
}

/// Viewers one worker task builds at least; a tick usually has few rebuilds,
/// so small tasks would cost more to schedule than to run.
const VIEWERS_PER_TASK: usize = 4;
/// The shared buildings as `viewer` sees them: its own copy only when it
/// has ordered a seat razed. The private buildings never repeat a shared id.
pub(super) fn with_own_razes(
    world: &GameWorld,
    public: &Arc<BuildingMap>,
    viewer: PlayerId,
) -> Arc<BuildingMap> {
    let mut shared = public.clone();
    for b in world.buildings() {
        if let Some(wire) = public
            .get(&b.id)
            .filter(|_| b.seat.razers.contains(&viewer))
        {
            let marked = economy::mark_razing(wire.clone(), &b, viewer);
            Arc::make_mut(&mut shared).insert(b.id, marked);
        }
    }
    shared
}

fn viewer_state(
    world: &GameWorld,
    sight: Sight,
    rebuild: bool,
    changes: &Changed,
    public: Option<&Arc<BuildingMap>>,
    private: Option<&BuildingMap>,
    land_due: bool,
) -> ViewerState {
    let viewer = sight.player;
    let players = economy::player(world, viewer)
        .map(|state| (state.player, state))
        .into_iter()
        .collect();
    let buildings = if let Some(public) = public {
        let shared = with_own_razes(world, public, viewer);
        Buildings::Full(shared, private.cloned().unwrap_or_default())
    } else if rebuild {
        Buildings::Full(
            Arc::new(economy::buildings(world, viewer)),
            BuildingMap::new(),
        )
    } else if sight.all {
        Buildings::Changes(
            changes
                .all
                .iter()
                .map(|id| {
                    let live = world.building(*id);
                    let shown = live.filter(|b| b.player == viewer || !b.is_unstarted());
                    let wire = shown
                        .map(|b| economy::mark_razing(wire_building_state(&b, None), &b, viewer));
                    (*id, wire)
                })
                .collect(),
        )
    } else {
        Buildings::Changes(
            changes
                .known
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
        minimap: None,
        players,
        land: land_due.then(|| world.land_control_seen(viewer, sight.all)),
        buildings,
        vision: sight.revision(world),
    }
}

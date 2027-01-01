//! Which buildings a viewer is shown.
use super::super::sight::Sight;
use super::wire_building_state;
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_protocol::GameplayBuildingState;
use aoe_simulation::{BuildingKind, GameBuilding, GameWorld};
use std::borrow::Cow;
use std::collections::BTreeMap;

pub(in crate::gameplay) fn building_in_camera(
    state: &GameplayBuildingState,
    player: PlayerId,
    region: TileRect,
) -> bool {
    state.player == player || overlaps(state.footprint, region)
}

pub(in crate::gameplay) fn overlaps(footprint: TileRect, region: TileRect) -> bool {
    footprint.min.x < region.max.x
        && footprint.max.x > region.min.x
        && footprint.min.y < region.max.y
        && footprint.max.y > region.min.y
}

/// The buildings a new view starts with, at most `limit`, and whether more
/// have to follow. What the camera shows comes first: a late player's own
/// roads and farms alone are more than one message holds, and a building in
/// front of him must not wait for them. Roads elsewhere come last.
pub(in crate::gameplay) fn first_buildings(
    world: &GameWorld,
    sight: Sight,
    region: TileRect,
    close: bool,
    limit: usize,
) -> (BTreeMap<EntityId, GameplayBuildingState>, bool) {
    let player = sight.player;
    if !sight.all && !world.fog_disabled() {
        let known = world.known_buildings(player);
        return first(known.iter().map(Cow::Borrowed), Some(player), region, limit);
    }
    let visible = world.buildings().filter(|b| {
        b.player == player || !b.is_unstarted() && (!close || overlaps(b.footprint, region))
    });
    let (mut shown, more) = first(visible, None, region, limit);
    for id in world.razed_seats(sight.player) {
        if let (Some(wire), Some(b)) = (shown.get_mut(&id), world.building(id)) {
            *wire = mark_razing(wire.clone(), &b, sight.player);
        }
    }
    (shown, more)
}

/// A viewer who sees everything shares one encoding, which carries nobody's
/// order to raze: this adds his own.
pub(in crate::gameplay) fn mark_razing(
    mut wire: GameplayBuildingState,
    state: &aoe_simulation::GameBuilding,
    viewer: PlayerId,
) -> GameplayBuildingState {
    if state.seat.razers.contains(&viewer) {
        wire.flags = wire.flags.with_siege(
            state.seat.held,
            true,
            state.seat.progress,
            state.seat.occupier,
        );
    }
    wire
}
/// Both live and remembered buildings arrive in id order. Once a message
/// fills, a later id can displace only the last of a lower priority group.
/// Skip conversion of everything that cannot enter the first message.
pub(super) fn first<'a>(
    buildings: impl Iterator<Item = Cow<'a, GameBuilding>>,
    viewer: Option<PlayerId>,
    region: TileRect,
    limit: usize,
) -> (BTreeMap<EntityId, GameplayBuildingState>, bool) {
    let mut groups = [Vec::new(), Vec::new(), Vec::new()];
    let mut count = 0;
    let mut more = false;
    for b in buildings {
        let priority = if overlaps(b.footprint, region) {
            0
        } else if b.kind == BuildingKind::Road {
            2
        } else {
            1
        };
        if count == limit {
            more = true;
            if groups[0].len() == limit {
                break;
            }
            let last = if groups[2].is_empty() { 1 } else { 2 };
            if priority >= last {
                continue;
            }
            groups[last].pop();
        } else {
            count += 1;
        }
        groups[priority].push((b.id, wire_building_state(&b, viewer)));
    }
    (groups.into_iter().flatten().collect(), more)
}

pub(in crate::gameplay) fn buildings(
    world: &GameWorld,
    player: PlayerId,
) -> BTreeMap<EntityId, GameplayBuildingState> {
    world
        .known_buildings(player)
        .iter()
        .map(|state| {
            let viewer = (!world.fog_disabled()).then_some(player);
            let wire = wire_building_state(state, viewer);
            (state.id, mark_razing(wire, state, player))
        })
        .collect()
}
#[cfg(test)]
pub(in crate::gameplay) fn subscription_buildings(
    world: &GameWorld,
    sight: impl Into<Sight>,
    camera: Option<TileRect>,
) -> BTreeMap<EntityId, GameplayBuildingState> {
    let sight = sight.into();
    let player = sight.player;
    if !sight.all && !world.fog_disabled() {
        return buildings(world, player);
    }
    world
        .buildings()
        .filter(|b| b.player == player || !b.is_unstarted())
        .filter(|b| b.player == player || camera.is_none_or(|region| overlaps(b.footprint, region)))
        .map(|b| (b.id, wire_building_state(&b, None)))
        .collect()
}

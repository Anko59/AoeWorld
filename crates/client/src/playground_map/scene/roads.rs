//! Dirt tracks use the pack's native terrain sheet and shared terrain blending.
use aoe_protocol::{BuildingKind, ConstructionState, GameplayBuildingState};
use aoe_rendering::SceneTerrain;

pub(super) fn paint<'a>(
    terrain: &mut [SceneTerrain],
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
) {
    let mut roads: Vec<_> = buildings
        .into_iter()
        .filter(|b| b.kind == BuildingKind::Road && b.construction == ConstructionState::Complete)
        .map(|b| (b.footprint.min.x, b.footprint.min.y))
        .collect();
    if roads.is_empty() {
        return;
    }
    roads.sort_unstable();
    for tile in terrain {
        if tile.surface.water == 0
            && roads
                .binary_search(&(
                    tile.position[0].floor() as i32,
                    tile.position[1].floor() as i32,
                ))
                .is_ok()
        {
            tile.material = 18;
            if let Some(appearance) = &mut tile.appearance {
                appearance.canopy_strength = 0;
                appearance.floor_strength = 0;
            }
        }
    }
}

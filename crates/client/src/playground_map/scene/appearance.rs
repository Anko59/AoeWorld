//! Contact distance and building appearance for scene actors.
use super::*;
/// Subunits from an attacker to its target's centre, or to the edge of a
/// building's footprint; `None` while the client does not know the target.
pub(super) fn target_distance(
    client: &Client,
    unit: &aoe_protocol::GameplayUnitState,
) -> Option<i64> {
    let target = unit.attack_target?;
    let (x, y) = (i64::from(unit.position.x), i64::from(unit.position.y));
    let (tx, ty) = if let Some(other) = client.units.get(&target) {
        (i64::from(other.position.x), i64::from(other.position.y))
    } else {
        // Snapshots arrive in ID order and merge_buildings preserves it.
        let buildings = &client.village.buildings;
        let index = buildings.binary_search_by_key(&target, |b| b.id).ok()?;
        let footprint = buildings[index].footprint;
        let tile = i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
        (
            x.clamp(
                i64::from(footprint.min.x) * tile,
                i64::from(footprint.max.x) * tile,
            ),
            y.clamp(
                i64::from(footprint.min.y) * tile,
                i64::from(footprint.max.y) * tile,
            ),
        )
    };
    Some(((x - tx).pow(2) + (y - ty).pow(2)).isqrt())
}

pub(crate) fn building_kind(
    building: &aoe_protocol::GameplayBuildingState,
) -> aoe_rendering::SceneUnitKind {
    #[cfg(test)]
    cache_tests::KEY_ENTRIES.with(|count| count.set(count.get() + 1));
    use aoe_rendering::SceneUnitKind as Art;
    let kind = standing_building_kind(building);
    if building.construction == aoe_protocol::ConstructionState::Complete {
        kind
    } else if let Some(art) =
        crate::building_ui::stone_foundation(building.kind, building.progress_permille)
    {
        art
    } else {
        kind.building_id()
            .map_or(kind, |id| Art::foundation(id as i16))
    }
}

pub(super) fn standing_building_kind(
    building: &aoe_protocol::GameplayBuildingState,
) -> aoe_rendering::SceneUnitKind {
    use aoe_protocol::{Age, BuildingKind as Kind};
    use aoe_rendering::SceneUnitKind as Art;
    if building.kind == Kind::TownCenter && building.age == Age::Dark {
        Art::TownCenter
    } else if building.age == Age::Feudal && building.kind == Kind::LumberCamp {
        Art::FeudalLumberCamp
    } else if building.age == Age::Feudal && building.kind == Kind::MiningCamp {
        Art::FeudalMiningCamp
    } else {
        Art::building(
            crate::building_ui::age_sprite_slot(building.kind, 1000, false, building.age) as u8,
        )
    }
}

/// Full native destruction followed by three seconds of its DAT corpse art.
pub(in super::super::super) fn rubble_ticks(
    client: &Client,
    building: &aoe_protocol::GameplayBuildingState,
) -> u64 {
    if let Some(millis) = civilisations::rubble_millis(building) {
        return (millis + 3000)
            .saturating_mul(u64::from(client.config.tick_hz))
            .div_ceil(1000);
    }
    let kind = aoe_rendering::SceneUnitKind::building(crate::building_ui::age_sprite_slot(
        building.kind,
        1000,
        false,
        building.age,
    ) as u8);
    let millis = client
        .art
        .compositions
        .iter()
        .find(|b| {
            Some(b.unit_id)
                == kind.oriented_building_id(crate::building_ui::building_facing(
                    building.kind,
                    1000,
                    building.footprint,
                    |_| false,
                ))
        })
        .map_or(0, |b| b.destruction_millis());
    (u64::from(millis) + 3000)
        .saturating_mul(u64::from(client.config.tick_hz))
        .div_ceil(1000)
}

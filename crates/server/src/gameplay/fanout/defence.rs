use std::sync::LazyLock;

use aoe_core::{DiplomaticStance, EntityId, PlayerId, TileCoord, TileRect};
use aoe_simulation::{BuildingKind, GameUnit, GameWorld};

static TOWN_DEFENCE_RADIUS: LazyLock<i32> =
    LazyLock::new(|| aoe_ai::Config::default().defend_radius);

/// Keep a town's visible attackers in the Rust seat's unit stream while its
/// camera follows a distant army. Query only the local spatial buckets.
pub(in crate::gameplay) fn contacts(
    world: &GameWorld,
    viewer: PlayerId,
    camera: TileRect,
    candidates: &mut Vec<EntityId>,
    limit: usize,
) -> Vec<GameUnit> {
    if limit == 0 {
        return Vec::new();
    }
    let radius = *TOWN_DEFENCE_RADIUS;
    let radius_squared = i64::from(radius).pow(2);
    let config = world.config();
    let mut contacts = Vec::new();
    for town in world
        .player_buildings_of(viewer, BuildingKind::TownCenter)
        .filter(|town| town.is_complete())
    {
        let footprint = town.footprint;
        let x = footprint.min.x + footprint.width() / 2;
        let y = footprint.min.y + footprint.height() / 2;
        let side = 2 * radius + 1;
        let lookout = TileRect::from_xywh(x - radius, y - radius, side, side)
            .clamp(config.width_tiles, config.height_tiles);
        if camera.contains(lookout.min)
            && camera.contains(TileCoord::new(lookout.max.x - 1, lookout.max.y - 1))
        {
            continue;
        }
        candidates.clear();
        world.collect_chunk_unit_ids(lookout, candidates);
        contacts.extend(candidates.iter().filter_map(|&id| {
            let unit = world.unit(id)?;
            let tile = unit.position.tile_floor();
            let distance_squared = (i64::from(tile.x) - i64::from(x)).pow(2)
                + (i64::from(tile.y) - i64::from(y)).pow(2);
            (distance_squared <= radius_squared
                && !camera.contains(tile)
                && world.diplomatic_stance(viewer, unit.player) == DiplomaticStance::Enemy
                && world.unit_visible_to(viewer, id))
            .then_some(unit)
        }));
    }
    contacts.sort_unstable_by_key(|unit| unit.id);
    contacts.dedup_by_key(|unit| unit.id);
    contacts.truncate(limit);
    contacts
}

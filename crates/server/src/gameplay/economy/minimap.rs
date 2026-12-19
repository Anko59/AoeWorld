//! Count authorized actors separately for each owner in each occupied cell.
use aoe_core::PlayerId;
use aoe_protocol::GameplayServerMessage;
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

/// Stagger alongside holdings, on even ticks for seats seen every other tick.
pub(crate) fn due(tick: aoe_core::Tick, viewer: PlayerId) -> bool {
    (tick.0 + 2 * u64::from(viewer.0)).is_multiple_of(20)
}

pub(crate) fn overview(world: &GameWorld, viewer: PlayerId) -> GameplayServerMessage {
    let config = world.config();
    let axis =
        |twice: i32, size: i32| (i64::from(twice) * 128 / i64::from(size)).clamp(0, 255) as u16;
    let cell = |x, y| axis(x, config.width_tiles) + 256 * axis(y, config.height_tiles);
    let units = world.units().filter_map(|u| {
        if u.hp == 0 || !world.unit_visible_to(viewer, u.id) {
            return None;
        }
        let p = u.position.tile_floor();
        Some((cell(2 * p.x + 1, 2 * p.y + 1), u.player))
    });
    let known = world.known_buildings(viewer);
    let buildings = known.iter().map(|b| {
        let f = b.footprint;
        (cell(f.min.x + f.max.x, f.min.y + f.max.y), b.player)
    });
    GameplayServerMessage::Minimap {
        units: layer(viewer, units),
        buildings: layer(viewer, buildings),
    }
}

fn layer(
    viewer: PlayerId,
    actors: impl Iterator<Item = (u16, PlayerId)>,
) -> Vec<(u16, PlayerId, u32)> {
    let mut counts = BTreeMap::new();
    for key in actors {
        *counts.entry(key).or_insert(0) += 1;
    }
    let mut entries: Vec<_> = counts
        .into_iter()
        .map(|((cell, player), count)| (cell, player, count))
        .collect();
    if !GameplayServerMessage::minimap_layer_fits(entries.len()) {
        // Preserve coverage of every occupied cell within the wire budget.
        // Prefer our actors, then the largest group. Never pool owners.
        for cell in entries.chunk_by_mut(|a, b| a.0 == b.0) {
            if let Some(best) = cell.iter().copied().max_by_key(|&(_, player, count)| {
                (player == viewer, count, std::cmp::Reverse(player))
            }) {
                cell[0] = best;
            }
        }
        entries.dedup_by_key(|entry| entry.0);
    }
    entries
}

#[path = "minimap/tests.rs"]
#[cfg(test)]
mod tests;

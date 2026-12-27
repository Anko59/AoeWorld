//! Count authorized actors separately for each owner in each occupied cell.
use crate::gameplay::sight::Sight;
use aoe_core::PlayerId;
use aoe_protocol::{GameplayServerMessage, UnitKind};
use aoe_simulation::GameWorld;
use aoe_simulation::workers::sort_unstable_by_key;

/// Holdings use even ticks for seats seen every other tick.
pub(crate) fn holdings_due(tick: aoe_core::Tick, viewer: PlayerId) -> bool {
    (tick.0 + 2 * u64::from(viewer.0)) % 20 == 4
}

/// Only humans receive this layer. Avoid the common land, holdings
/// and AI fog updates while maintaining one report every two seconds.
pub(crate) fn map_due(tick: aoe_core::Tick, viewer: PlayerId) -> bool {
    (tick.0 + 2 * u64::from(viewer.0)) % 20 == 7
}

pub(crate) fn overview(world: &GameWorld, sight: impl Into<Sight>) -> GameplayServerMessage {
    let sight = sight.into();
    let config = world.config();
    let axis =
        |twice: i32, size: i32| (i64::from(twice) * 128 / i64::from(size)).clamp(0, 255) as u16;
    let cell = |x, y| axis(x, config.width_tiles) + 256 * axis(y, config.height_tiles);
    let mut foreign = Vec::new();
    let units = world
        .minimap_units(sight.player, sight.all, |p| cell(2 * p.x + 1, 2 * p.y + 1))
        .into_iter()
        .map(|(at, player, kind, n)| {
            if player != sight.player {
                foreign.push((at, player, crate::gameplay::economy::wire_kind(kind), n));
            }
            (at, player, n)
        });
    let buildings = world
        .minimap_buildings(sight.player, sight.all, |f| {
            cell(f.min.x + f.max.x, f.min.y + f.max.y)
        })
        .into_iter()
        .map(|(at, owner)| (at, owner, 1));
    let [units, buildings] = layers(units, buildings);
    GameplayServerMessage::Minimap {
        units,
        buildings,
        forces: forces(&foreign),
    }
}

/// Men per cell and owner, civilians apart, each with its commonest unit kind.
fn forces(men: &[(u16, PlayerId, UnitKind, u32)]) -> Vec<(u16, PlayerId, UnitKind, u32)> {
    let force = |r: &(u16, PlayerId, UnitKind, u32)| (r.0, r.1, r.2.is_civilian());
    let mut rows = men.to_vec();
    let mut side = 1u16;
    loop {
        for row in &mut rows {
            row.0 = center(row.0, side);
        }
        sort_unstable_by_key(&mut rows, |r| (force(r), r.2 as u16));
        rows.dedup_by(|next, kept| {
            let same = (next.0, next.1, next.2) == (kept.0, kept.1, kept.2);
            if same {
                kept.3 += next.3;
            }
            same
        });
        let forces = || rows.chunk_by(|a, b| force(a) == force(b));
        if GameplayServerMessage::minimap_layer_fits(forces().count()) {
            return forces()
                .filter_map(|kinds| {
                    // Of equal kinds the first in the list of kinds leads.
                    let lead = kinds.iter().rev().max_by_key(|r| r.3)?;
                    let total = kinds.iter().map(|r| r.3).sum();
                    Some((lead.0, lead.1, lead.2, total))
                })
                .collect();
        }
        side *= 2;
    }
}

type Layer = Vec<(u16, PlayerId, u32)>;

fn layers(
    units: impl Iterator<Item = (u16, PlayerId, u32)>,
    buildings: impl Iterator<Item = (u16, PlayerId, u32)>,
) -> [Layer; 2] {
    let mut layers = [units.collect::<Layer>(), buildings.collect()].map(merged);
    let mut side = 1u16;
    // At side 256 even every possible PlayerId fits in one cell. Both layers
    // always use the same grid.
    while !layers
        .iter()
        .all(|layer| GameplayServerMessage::minimap_layer_fits(layer.len()))
    {
        side *= 2;
        layers = layers.map(|mut layer| {
            for row in &mut layer {
                row.0 = center(row.0, side);
            }
            merged(layer)
        });
    }
    layers
}

/// One row for each cell and owner, in their order. Sorting the whole list
/// once costs a small part of a tree with one look-up for each building.
fn merged(mut layer: Layer) -> Layer {
    sort_unstable_by_key(&mut layer, |r| (r.0, r.1));
    layer.dedup_by(|next, kept| {
        let same = (next.0, next.1) == (kept.0, kept.1);
        if same {
            kept.2 += next.2;
        }
        same
    });
    layer
}

/// Snap both bytes (x and y) to the middle of their power-of-two block.
fn center(cell: u16, side: u16) -> u16 {
    (cell & !((side - 1) * 0x0101)) | ((side / 2) * 0x0101)
}

#[path = "minimap/tests.rs"]
#[cfg(test)]
mod tests;

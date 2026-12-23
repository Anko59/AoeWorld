//! Count authorized actors separately for each owner in each occupied cell.
use crate::gameplay::sight::Sight;
use aoe_core::PlayerId;
use aoe_protocol::{GameplayServerMessage, UnitKind};
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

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
    let units = world.units().filter_map(|u| {
        if u.hp == 0 || !sight.unit(world, u.player, u.id) {
            return None;
        }
        let p = u.position.tile_floor();
        let at = cell(2 * p.x + 1, 2 * p.y + 1);
        if u.player != sight.player {
            foreign.push((at, u.player, crate::gameplay::economy::wire_kind(u.kind)));
        }
        Some((at, u.player))
    });
    let place = |b: &aoe_simulation::GameBuilding| {
        let f = b.footprint;
        (cell(f.min.x + f.max.x, f.min.y + f.max.y), b.player)
    };
    let [units, buildings] = if sight.all {
        // Read in place: a late world has too many buildings to copy.
        let started = world
            .buildings()
            .filter(|b| b.player == sight.player || !b.is_unstarted());
        layers(units, started.map(|b| place(&b)))
    } else {
        let known = world.known_buildings(sight.player);
        layers(units, known.iter().map(place))
    };
    GameplayServerMessage::Minimap {
        units,
        buildings,
        forces: forces(&foreign),
    }
}

/// Men per cell and owner, civilians apart, each with its commonest unit kind.
fn forces(men: &[(u16, PlayerId, UnitKind)]) -> Vec<(u16, PlayerId, UnitKind, u32)> {
    let mut side = 1u16;
    loop {
        let mut counts = BTreeMap::<_, BTreeMap<u16, (UnitKind, u32)>>::new();
        for &(cell, owner, kind) in men {
            counts
                .entry((center(cell, side), owner, kind.is_civilian()))
                .or_default()
                .entry(kind as u16)
                .or_insert((kind, 0))
                .1 += 1;
        }
        if GameplayServerMessage::minimap_layer_fits(counts.len()) {
            let most = |kinds: BTreeMap<u16, (UnitKind, u32)>| {
                let total = kinds.values().map(|kind| kind.1).sum();
                let lead = kinds.into_values().rev().max_by_key(|kind| kind.1);
                lead.map(|(kind, _)| (kind, total))
            };
            return counts
                .into_iter()
                .filter_map(|((cell, owner, _), kinds)| {
                    most(kinds).map(|(kind, total)| (cell, owner, kind, total))
                })
                .collect();
        }
        side *= 2;
    }
}

type Layer = Vec<(u16, PlayerId, u32)>;

fn layers(
    units: impl Iterator<Item = (u16, PlayerId)>,
    buildings: impl Iterator<Item = (u16, PlayerId)>,
) -> [Layer; 2] {
    let mut counts = [BTreeMap::new(), BTreeMap::new()];
    let mut side = 1u16;
    let actors = units
        .map(|actor| (0, actor))
        .chain(buildings.map(|actor| (1, actor)));
    for (index, (cell, owner)) in actors {
        *counts[index]
            .entry((center(cell, side), owner))
            .or_insert(0) += 1;
        // Bound scratch space as we go. At side 256 even every possible
        // PlayerId fits in one cell. Both layers always use the same grid.
        while !GameplayServerMessage::minimap_layer_fits(counts[index].len()) {
            side *= 2;
            for layer in &mut counts {
                for ((cell, owner), count) in std::mem::take(layer) {
                    *layer.entry((center(cell, side), owner)).or_insert(0) += count;
                }
            }
        }
    }
    counts.map(|layer| {
        layer
            .into_iter()
            .map(|((cell, owner), count)| (cell, owner, count))
            .collect()
    })
}

/// Snap both bytes (x and y) to the middle of their power-of-two block.
fn center(cell: u16, side: u16) -> u16 {
    (cell & !((side - 1) * 0x0101)) | ((side / 2) * 0x0101)
}

#[path = "minimap/tests.rs"]
#[cfg(test)]
mod tests;

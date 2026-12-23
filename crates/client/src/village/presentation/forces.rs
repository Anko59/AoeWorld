//! Foreign men the far view knows only as counts per map cell.
use super::super::{Client, diplomacy, owner};
use aoe_core::{PlayerId, TileRect};
use aoe_protocol::{MAX_SUBSCRIBED_UNITS, UnitKind};
use std::collections::BTreeMap;

#[wasm_bindgen::prelude::wasm_bindgen(
    inline_js = "export function forces_update(values) { window.aoeNavigation?.strategic?.forces?.(values); }"
)]
extern "C" {
    fn forces_update(values: &[f64]);
}

/// Tells the far view of foreign men in the same update as the streamed men, so
/// that an army which changes from one to the other never shows twice or not at all.
pub(in crate::playground::game) fn forces(client: &Client) {
    if client.village.forces_due.replace(false) {
        forces_update(&far_forces(client));
    }
}

/// The blocks of the 256-square raster the server counted foreign men in. It
/// widens them, a power of two at a time, only while the rows do not fit.
struct Blocks {
    side: u16,
    size: [i32; 2],
}

impl Blocks {
    fn of(rows: &[(u16, PlayerId, UnitKind, u32)], size: [i32; 2]) -> Self {
        // A wider block takes in at most four, so fewer rows were never widened.
        // The others all name the middle of their block.
        let widened = rows.len() > MAX_SUBSCRIBED_UNITS / 4;
        let middle = |side: u16| {
            rows.iter().all(|&(cell, ..)| {
                let axes = cell.to_le_bytes().map(u16::from);
                axes.iter().all(|axis| axis % side == side / 2)
            })
        };
        let side = (1..=8)
            .map(|power| 1u16 << power)
            .find(|&side| widened && middle(side));
        Self {
            side: side.unwrap_or(1),
            size,
        }
    }

    /// The first cell of the block that holds `cell`, along x and y.
    fn first(&self, cell: [u16; 2]) -> [u16; 2] {
        cell.map(|axis| axis / self.side * self.side)
    }

    /// The block a man on this tile is counted in, as the server finds it.
    fn at(&self, tile: [i32; 2]) -> [u16; 2] {
        self.first([0, 1].map(|axis| {
            let twice = i64::from(2 * tile[axis] + 1);
            (twice * 128 / i64::from(self.size[axis])).clamp(0, 255) as u16
        }))
    }

    /// Whether every tile counted in the block lies in the region.
    fn inside(&self, first: [u16; 2], region: TileRect) -> bool {
        let ends = [[region.min.x, region.max.x], [region.min.y, region.max.y]];
        [0, 1].into_iter().all(|axis| {
            let edge = |cell: u16| i64::from(cell) * i64::from(self.size[axis]);
            // The middles of the tiles just outside the region, in 256ths of a tile.
            let [before, after] =
                [ends[axis][0] - 1, ends[axis][1]].map(|tile| i64::from(2 * tile + 1) * 128);
            before < edge(first[axis]) && after >= edge(first[axis] + self.side)
        })
    }
}

/// Foreign men the detailed stream around the camera does not reach:
/// `[x, y, owner, colour, unit kind, men, civilian]` per map cell. A block the
/// edge of the stream cuts through counts only the men who do not come one by one.
pub(in crate::playground::game) fn far_forces(client: &Client) -> Vec<f64> {
    let viewer = owner(client);
    let size = [client.config.width_tiles, client.config.height_tiles];
    let rows = &client.village.forces;
    let blocks = Blocks::of(rows, size);
    let mut streamed = BTreeMap::<_, u32>::new();
    if let Some(region) = client.streamed_region {
        for unit in client.units.values() {
            let tile = unit.position.as_tiles().map(|axis| axis.floor() as i32);
            let block = blocks.at(tile);
            if unit.player != viewer
                && unit.hp > 0
                && !blocks.inside(block, region)
                && client.fog.state(tile) == 2
            {
                *streamed
                    .entry((block, unit.player, unit.kind.is_civilian()))
                    .or_default() += 1;
            }
        }
    }
    let mut values = Vec::with_capacity(rows.len() * 7);
    for &(cell, player, kind, count) in rows {
        let block = blocks.first(cell.to_le_bytes().map(u16::from));
        let inside = client
            .streamed_region
            .is_some_and(|region| blocks.inside(block, region));
        let single = streamed.get(&(block, player, kind.is_civilian()));
        let count = count.saturating_sub(single.copied().unwrap_or(0));
        if inside || count == 0 {
            continue;
        }
        let [x, y] = crate::strategic::minimap_position(cell, size);
        let [r, g, b] = diplomacy::map_colour(client, player, viewer).map(u32::from);
        values.extend([
            x,
            y,
            f64::from(player.0),
            f64::from(r << 16 | g << 8 | b),
            f64::from(kind as u16),
            f64::from(count),
            f64::from(u8::from(kind.is_civilian())),
        ]);
    }
    values
}

#[path = "forces_tests.rs"]
#[cfg(test)]
mod tests;

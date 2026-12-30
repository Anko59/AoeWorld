//! A shortest walk witnesses the lower bound. Read only the chunks it
//! crosses. A blocked walk proves nothing and leaves the exact field to
//! decide.
use super::super::NEIGHBORS;
use super::{AREA, Ground, field, ground::chunk_index, page};
use aoe_core::{TileCoord, TileRect};
use aoe_map::CHUNK_TILES;
use std::collections::BTreeMap;

type Steps = Box<[Option<u8>; AREA]>;

#[derive(Default)]
pub(super) struct Paths(BTreeMap<(i32, i32), Steps>);

impl Paths {
    pub(super) fn open(&mut self, ground: &Ground<'_>, tile: TileCoord) -> bool {
        let config = ground.world.config;
        let size = (config.width_tiles, config.height_tiles);
        let key = page(tile, CHUNK_TILES);
        self.0
            .entry(key)
            .or_insert_with(|| Box::new(ground.steps(key, size)))[chunk_index(tile)]
        .is_some()
    }

    // Follow one octile shortest path backwards, testing each edge in
    // the forward direction. The first open exit is seeded at the
    // remaining straight cost from the centre, even beside water.
    pub(super) fn clear(
        &mut self,
        ground: &Ground<'_>,
        origin: TileRect,
        mut tile: TileCoord,
    ) -> bool {
        let config = ground.world.config;
        let size = (config.width_tiles, config.height_tiles);
        let center = field::center(origin);
        let mut direction = None;
        while !origin.contains(tile) {
            let key = page(tile, CHUNK_TILES);
            let steps = self
                .0
                .entry(key)
                .or_insert_with(|| Box::new(ground.steps(key, size)));
            loop {
                let Some(mask) = steps[chunk_index(tile)] else {
                    return false;
                };
                if direction.is_some_and(|bit: usize| mask & (1 << bit) == 0) {
                    return false;
                }
                let dx = (tile.x - center.x).signum();
                let dy = (tile.y - center.y).signum();
                tile = TileCoord::new(tile.x - dx, tile.y - dy);
                if origin.contains(tile) {
                    return true;
                }
                direction = NEIGHBORS.iter().position(|&step| step == (dx, dy));
                if page(tile, CHUNK_TILES) != key {
                    break;
                }
            }
        }
        true
    }
}

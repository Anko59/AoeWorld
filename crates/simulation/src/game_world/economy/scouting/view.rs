//! What a player knows of one chunk and the ground round it, as rows of bits.
use crate::GameWorld;
use aoe_core::{PlayerId, TileCoord};

const CHUNK: i32 = aoe_map::CHUNK_TILES;
/// The chunk with its eight neighbours.
const SIDE: i32 = 3 * CHUNK;
/// Tiles a goal's surroundings reach to each side: what a scout sees there.
const ROUND: i32 = 12;
/// Dark tiles round a goal on a straight border of the known land. More than
/// that makes a goal no better.
pub(super) const WIDE_DARK: u32 = (ROUND * (2 * ROUND + 1)) as u32;

pub(super) struct ChunkView {
    /// The tile of the first bit of the first row.
    corner: TileCoord,
    known: [u128; SIDE as usize],
    dark: [u128; SIDE as usize],
}

impl ChunkView {
    pub(super) fn of(world: &GameWorld, player: PlayerId, chunk: (i32, i32)) -> Self {
        let corner = TileCoord::new((chunk.0 - 1) * CHUNK, (chunk.1 - 1) * CHUNK);
        let mut known = [0_u128; SIDE as usize];
        for cy in 0..3 {
            for cx in 0..3 {
                let at = (chunk.0 - 1 + cx, chunk.1 - 1 + cy);
                let Some(bits) = world.explored_chunk(player, at) else {
                    continue;
                };
                for row in 0..CHUNK {
                    let word = bits[(row / 2) as usize] >> ((row % 2) * CHUNK);
                    known[(cy * CHUNK + row) as usize] |= u128::from(word as u32) << (cx * CHUNK);
                }
            }
        }
        // Beyond the edge of the map nothing is dark.
        let config = world.config();
        let left = (-corner.x).max(0);
        let right = (config.width_tiles - corner.x).clamp(0, SIDE);
        let land = ((1_u128 << right) - 1) & !((1_u128 << left) - 1);
        let mut dark = [0_u128; SIDE as usize];
        for (row, dark) in dark.iter_mut().enumerate() {
            let y = corner.y + row as i32;
            if (0..config.height_tiles).contains(&y) {
                *dark = land & !known[row];
            }
        }
        Self {
            corner,
            known,
            dark,
        }
    }

    /// The known tiles of the chunk beside an unknown one.
    pub(super) fn border(&self) -> impl Iterator<Item = TileCoord> + '_ {
        let middle = u128::from(u32::MAX) << CHUNK;
        (CHUNK..2 * CHUNK).flat_map(move |y| {
            let row = y as usize;
            let beside =
                self.dark[row] << 1 | self.dark[row] >> 1 | self.dark[row - 1] | self.dark[row + 1];
            let mut bits = self.known[row] & middle & beside;
            std::iter::from_fn(move || {
                let x = (bits != 0).then(|| bits.trailing_zeros() as i32)?;
                bits &= bits - 1;
                Some(TileCoord::new(self.corner.x + x, self.corner.y + y))
            })
        })
    }

    /// Unknown tiles a scout standing on `tile` of the chunk would see.
    pub(super) fn dark_round(&self, tile: TileCoord) -> u32 {
        let (x, y) = (tile.x - self.corner.x, tile.y - self.corner.y);
        let mask = ((1_u128 << (2 * ROUND + 1)) - 1) << (x - ROUND);
        (y - ROUND..=y + ROUND)
            .map(|row| (self.dark[row as usize] & mask).count_ones())
            .sum()
    }
}

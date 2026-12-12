//! Dense terrain shared by territory, land and portal queries. A single
//! height comparison per neighbour gives all eight directions, including
//! the two orthogonal checks required by each diagonal. No bridge edges
//! are inferred here: the deck-aware readers handle those chunks.
use crate::CHUNK_TILES;
const EDGE: usize = CHUNK_TILES as usize;
const WIDTH: usize = EDGE + 2;
const LEN: usize = WIDTH * WIDTH;

pub(super) struct Surface {
    walks: [bool; LEN],
    level: [i16; LEN],
}

impl Surface {
    pub(super) fn new() -> Self {
        Self {
            walks: [false; LEN],
            level: [0; LEN],
        }
    }

    /// The one-tile border belongs to the caller. A portal graph leaves it
    /// closed, while regions read the adjoining chunk's heights and blockers.
    #[inline]
    pub(super) fn include(&mut self, x: usize, y: usize, level: i16) {
        self.walks[y * WIDTH + x] = true;
        self.level[y * WIDTH + x] = level;
    }

    pub(super) fn masks(&self) -> [u8; EDGE * EDGE] {
        let mut masks = [0; EDGE * EDGE];
        for y in 1..=EDGE {
            let at = y * WIDTH + 1;
            let out = (y - 1) * EDGE;
            for x in 0..EDGE {
                let i = at + x;
                let clear = |j: usize| self.walks[j] & (self.level[i].abs_diff(self.level[j]) <= 1);
                let n = clear(i - WIDTH);
                let w = clear(i - 1);
                let e = clear(i + 1);
                let s = clear(i + WIDTH);
                let links = [
                    n & w & clear(i - WIDTH - 1),
                    n,
                    n & e & clear(i - WIDTH + 1),
                    w,
                    e,
                    s & w & clear(i + WIDTH - 1),
                    s,
                    s & e & clear(i + WIDTH + 1),
                ];
                let mask = links
                    .into_iter()
                    .enumerate()
                    .fold(0u8, |bits, (i, link)| bits | (u8::from(link) << i));
                masks[out + x] = if self.walks[i] { mask } else { 0 };
            }
        }
        masks
    }
}

#[cfg(test)]
mod tests;

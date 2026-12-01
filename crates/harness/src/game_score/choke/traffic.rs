//! The traffic through the necks of a whole map, in a game played from a stage (#1109, step 6):
//! a line across every neck the survey keeps (`report::neck_lines`), each watched like the choke
//! of a staged scenario (`watch`). A unit is shown only to the necks near it, through an index of
//! cells, so the watch costs little at tens of thousands of units. It only reads: the world is the
//! same with or without it.
use super::{ChokeWatch, Corridor, Moves, TILE, Walker};
use std::collections::BTreeMap;

/// The side of a cell of the index, in tiles.
const CELL: i32 = 32;

pub(in crate::game_score) struct Traffic {
    watches: Vec<ChokeWatch>,
    /// The watches whose neck, with its reach, touches each cell.
    cells: BTreeMap<(i32, i32), Vec<usize>>,
}

impl Traffic {
    pub fn new(necks: &[Corridor]) -> Self {
        let mut cells: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
        for (index, neck) in necks.iter().enumerate() {
            // The watch counts a unit inside the neck up to half its length and a tile from the
            // line; one tile more, so that a unit is seen on both sides before it crosses.
            let reach = i32::try_from(neck.length / 2).unwrap_or(i32::MAX / 4) + 2;
            let (a, b) = neck.ends;
            let low = (
                (a.0.min(b.0) - reach).div_euclid(CELL),
                (a.1.min(b.1) - reach).div_euclid(CELL),
            );
            let high = (
                (a.0.max(b.0) + reach).div_euclid(CELL),
                (a.1.max(b.1) + reach).div_euclid(CELL),
            );
            for x in low.0..=high.0 {
                for y in low.1..=high.1 {
                    cells.entry((x, y)).or_default().push(index);
                }
            }
        }
        Self {
            watches: necks
                .iter()
                .map(|neck| ChokeWatch::for_traffic(neck.ends, neck.length))
                .collect(),
            cells,
        }
    }

    /// The necks watched.
    pub fn len(&self) -> usize {
        self.watches.len()
    }

    /// One unit after a tick: every neck near it sees it, and `moves` takes what they show.
    pub fn see(&mut self, unit: Walker, moves: &mut Moves) {
        let tile = |subunits: i32| subunits.div_euclid(TILE as i32);
        let cell = (
            tile(unit.position.0).div_euclid(CELL),
            tile(unit.position.1).div_euclid(CELL),
        );
        if let Some(indices) = self.cells.get(&cell) {
            for &index in indices {
                if let Some(watch) = self.watches.get_mut(index) {
                    watch.see(unit, moves);
                }
            }
        }
    }
}

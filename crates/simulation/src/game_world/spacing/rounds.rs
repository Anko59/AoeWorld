//! Which bodies may decide about their spacing at the same time.
use super::super::{GameWorld, UnitTask, wildlife::CELL_TILES};
use aoe_core::TileCoord;

/// A body reads at most two tiles about and steps at most into the next one,
/// so two bodies further apart than this many tiles never meet in one pass.
const NEAR: i32 = 3;

/// The latest round that writes to a crowd cell, and that reads its bodies.
#[derive(Clone, Copy, Default)]
struct Crowd {
    written: usize,
    read: usize,
}

/// Blocks of `size` tiles within `reach` of a tile.
fn blocks(tile: TileCoord, reach: i32, size: i32) -> impl Iterator<Item = (i32, i32)> {
    let span = move |v: i32| (v - reach).div_euclid(size)..=(v + reach).div_euclid(size);
    span(tile.y).flat_map(move |y| span(tile.x).map(move |x| (x, y)))
}

impl GameWorld {
    /// The turns in rounds. A body waits for every earlier one it may see or
    /// be seen by, so nobody in a round sees another's step and each decides
    /// as if all before it had stepped and nobody after it.
    pub(super) fn spacing_rounds(&self, turns: &[usize]) -> Vec<Vec<usize>> {
        const BLOCK: i32 = 2;
        // Rounds are counted from one: nothing recorded is round zero.
        let mut latest = aoe_map::FastMap::<(i32, i32), usize>::default();
        let mut crowds = aoe_map::FastMap::<(i32, i32), Crowd>::default();
        let mut rounds: Vec<Vec<usize>> = Vec::new();
        for &index in turns {
            let unit = &self.units[index].state;
            let tile = unit.position.tile_floor();
            // A gatherer samples whole crowd cells, whose order changes with
            // every body that enters or leaves them.
            let samples = unit.task == UnitTask::Gathering;
            let mut before = blocks(tile, NEAR, BLOCK)
                .filter_map(|at| latest.get(&at).copied())
                .max()
                .unwrap_or(0);
            for crowd in blocks(tile, 1, CELL_TILES).filter_map(|at| crowds.get(&at)) {
                before = before.max(if samples {
                    crowd.read.max(crowd.written)
                } else {
                    crowd.read
                });
            }
            let round = before + 1;
            latest.insert((tile.x.div_euclid(BLOCK), tile.y.div_euclid(BLOCK)), round);
            for at in blocks(tile, 1, CELL_TILES) {
                let crowd = crowds.entry(at).or_default();
                crowd.written = crowd.written.max(round);
                if samples {
                    crowd.read = crowd.read.max(round);
                }
            }
            if rounds.len() < round {
                rounds.push(Vec::new());
            }
            rounds[before].push(index);
        }
        rounds
    }
}

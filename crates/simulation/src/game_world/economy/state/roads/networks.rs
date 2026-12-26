//! A cell belongs to the same possible road network as all its occupied
//! neighbours. Keep those components on edits so the first march after a
//! change never has to build a world index while other workers wait.
use super::{CELL, Network, Roads, TileCoord, around};

impl Network {
    fn new(cell: TileCoord) -> Self {
        let min = TileCoord::new(cell.x * CELL, cell.y * CELL);
        Self {
            min,
            max: TileCoord::new(min.x + CELL - 1, min.y + CELL - 1),
            first: cell,
            cells: vec![cell],
        }
    }

    fn add(&mut self, cell: TileCoord) {
        let (x, y) = (cell.x * CELL, cell.y * CELL);
        self.min = TileCoord::new(self.min.x.min(x), self.min.y.min(y));
        self.max = TileCoord::new(self.max.x.max(x + CELL - 1), self.max.y.max(y + CELL - 1));
        self.first = self.first.min(cell);
        self.cells.push(cell);
    }
}

impl Roads {
    /// Adding a cell joins at most eight neighbours. Keep the largest
    /// component under its old storage key, even when the new cell comes
    /// first in coordinate order. Only relabel the smaller components.
    pub(super) fn join_networks(&mut self, cell: TileCoord) {
        let mut neighbours = Vec::new();
        for at in around(cell) {
            if let Some(entry) = self.cells.get(&at)
                && !neighbours.contains(&entry.network)
            {
                neighbours.push(entry.network);
            }
        }
        let keep = neighbours
            .iter()
            .copied()
            .max_by_key(|key| self.networks[key].cells.len())
            .unwrap_or(cell);
        if let Some(entry) = self.cells.get_mut(&cell) {
            entry.network = keep;
        }
        self.networks
            .entry(keep)
            .and_modify(|network| network.add(cell))
            .or_insert_with(|| Network::new(cell));
        for key in neighbours {
            if key != keep
                && let Some(part) = self.networks.remove(&key)
                && let Some(network) = self.networks.get_mut(&keep)
            {
                for at in part.cells {
                    if let Some(entry) = self.cells.get_mut(&at) {
                        entry.network = keep;
                    }
                    network.add(at);
                }
            }
        }
    }

    /// Every surviving piece has a neighbour of the removed cell. Flood
    /// only the old network, rebuilding the bounds even when it stays whole.
    pub(super) fn split_network(&mut self, key: TileCoord, cell: TileCoord) {
        let Some(old) = self.networks.remove(&key) else {
            return;
        };
        if old.cells.len() == 1 {
            return;
        }
        let mut left: aoe_map::FastSet<_> = old.cells.into_iter().collect();
        left.remove(&cell);
        for seed in around(cell) {
            if !left.remove(&seed) {
                continue;
            }
            let mut network = Network::new(seed);
            let mut next = 0;
            while let Some(&at) = network.cells.get(next) {
                next += 1;
                if let Some(entry) = self.cells.get_mut(&at) {
                    entry.network = seed;
                }
                for neighbour in around(at) {
                    if left.remove(&neighbour) {
                        network.add(neighbour);
                    }
                }
            }
            self.networks.insert(seed, network);
        }
        debug_assert!(left.is_empty());
    }
}

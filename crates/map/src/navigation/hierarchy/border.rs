//! A portal touches the chunk rim and its one-tile halo. Reuse the grid's
//! interior and read each outside tile at most once, even on steep seams
//! where both directions of every diagonal have to be proved.
use super::*;

const SIDE: usize = CHUNK_TILES as usize + 2;

#[derive(Clone, Copy, Default)]
struct Sample {
    open: bool,
    land: bool,
    height: i16,
    mud: bool,
    deck: bool,
}

struct Border<'a> {
    ground: &'a Ground<'a>,
    origin: TileCoord,
    cells: &'a [Option<WalkCell>],
    grid: &'a grid::Grid,
    samples: [Option<Sample>; SIDE * SIDE],
}

pub(super) fn portals(
    ground: &Ground<'_>,
    key: Key,
    grid: &grid::Grid,
    cells: &[Option<WalkCell>],
) -> Result<Vec<Portal>> {
    let origin = grid::tile(key, 0);
    Border {
        ground,
        origin,
        cells,
        grid,
        samples: [None; SIDE * SIDE],
    }
    .collect(key, origin)
}

impl Border<'_> {
    fn sample(&mut self, tile: TileCoord) -> Result<Sample> {
        let x = (tile.x - self.origin.x + 1) as usize;
        let y = (tile.y - self.origin.y + 1) as usize;
        let slot = &mut self.samples[y * SIDE + x];
        if let Some(sample) = *slot {
            return Ok(sample);
        }
        let inside = (1..SIDE - 1).contains(&x) && (1..SIDE - 1).contains(&y);
        let cell = if inside {
            self.cells[grid::index(tile)]
        } else {
            self.ground
                .generator
                .walk_at_with_cancel(tile, self.ground.cancelled)?
        };
        let overlay = self.ground.overlay;
        let deck = overlay.bridge_connections(tile).is_some();
        let sample = cell.map_or_else(Sample::default, |cell| Sample {
            open: if inside {
                self.grid.open[grid::index(tile)]
            } else {
                (cell.passable || deck)
                    && !overlay.blocks_tile(tile)
                    && cell.node.is_none_or(|node| !overlay.blocks_node(node))
            },
            land: cell.passable && cell.walkable_surface,
            height: cell.game_height_level,
            mud: cell.mud,
            deck,
        });
        *slot = Some(sample);
        Ok(sample)
    }

    fn is_open(&mut self, tile: TileCoord) -> Result<bool> {
        Ok(self.sample(tile)?.open)
    }

    fn edge(&mut self, from: TileCoord, to: TileCoord) -> Result<bool> {
        let a = self.sample(from)?;
        let b = self.sample(to)?;
        if a.deck || b.deck {
            return Ok(self.ground.overlay.bridge_edge(from, to) == Some(true));
        }
        Ok(a.land && b.land && a.height.abs_diff(b.height) <= 1)
    }

    fn diagonal_transition(&mut self, from: TileCoord, to: TileCoord) -> Result<Option<u32>> {
        if !self.is_open(from)? || !self.is_open(to)? || !self.edge(from, to)? {
            return Ok(None);
        }
        if self.ground.overlay.bridge_edge(from, to) == Some(true) {
            return Ok(Some(step_cost(from, to, false)));
        }
        let corners = [TileCoord::new(to.x, from.y), TileCoord::new(from.x, to.y)];
        for corner in corners {
            if !self.is_open(corner)? || !self.edge(from, corner)? {
                return Ok(None);
            }
        }
        for corner in corners {
            if self.edge(corner, to)? {
                return Ok(None);
            }
        }
        Ok(Some(step_cost(from, to, self.sample(to)?.mud)))
    }

    fn collect(&mut self, key: Key, origin: TileCoord) -> Result<Vec<Portal>> {
        let mut portals = Vec::new();
        for side in 0..4 {
            let border = |i| border_pair(side, origin, i);
            let mut open = [false; CHUNK_TILES as usize];
            let mut linked = [false; CHUNK_TILES as usize];
            for i in 0..CHUNK_TILES {
                let (a, b) = border(i);
                open[i as usize] = self.is_open(a)? && self.is_open(b)? && self.edge(a, b)?;
                if i > 0 && open[i as usize] && open[i as usize - 1] {
                    let (before_a, before_b) = border(i - 1);
                    linked[i as usize] = self.edge(before_a, a)? && self.edge(before_b, b)?;
                }
            }
            for (start, end) in entrance_runs(&open, &linked) {
                let (tile, cross) = border((start + end - 1) / 2);
                portals.push(Portal {
                    tile,
                    cross,
                    crossing_cost: step_cost(tile, cross, self.sample(cross)?.mud),
                    bidirectional: true,
                });
            }
        }
        // Only diagonal border transitions that have no two-cardinal-step
        // equivalent need extra portals. Most chunks have none.
        for at in 0..grid::CELLS {
            let from = grid::tile(key, at);
            if from.x != origin.x
                && from.x != origin.x + CHUNK_TILES - 1
                && from.y != origin.y
                && from.y != origin.y + CHUNK_TILES - 1
            {
                continue;
            }
            if !self.is_open(from)? {
                continue;
            }
            for (dx, dy) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                let to = TileCoord::new(from.x + dx, from.y + dy);
                if inside(key, to) {
                    continue;
                }
                // Flat land side crossings have a cardinal equivalent, but
                // a diagonal bridge's side cells may be water. Keep its exact
                // portal even when the terrain heights are uniform.
                if self.grid.uniform_height
                    && (chunk_of(to).0 == key.0 || chunk_of(to).1 == key.1)
                    && self.ground.overlay.bridge_edge(from, to) != Some(true)
                {
                    continue;
                }
                if let Some(cost) = self.diagonal_transition(from, to)? {
                    portals.push(Portal {
                        tile: from,
                        cross: to,
                        crossing_cost: cost,
                        bidirectional: false,
                    });
                }
                if self.diagonal_transition(to, from)?.is_some() {
                    portals.push(Portal {
                        tile: from,
                        cross: to,
                        crossing_cost: 0,
                        bidirectional: false,
                    });
                }
            }
        }
        Ok(portals)
    }
}

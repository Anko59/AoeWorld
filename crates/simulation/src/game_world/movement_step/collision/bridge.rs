//! Static clearance along continuous raster bridge decks.
use crate::{GameWorld, Terrain, UnitKind};
use aoe_core::{TileCoord, WorldPosition};

impl GameWorld {
    /// Physical steps on a diagonal deck may cross a water cell before crossing
    /// the next raster cell's other axis. Tile connectivity guides the global
    /// route; it must not reject a swept body supported by the continuous deck.
    pub(crate) fn unit_position_step_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> Result<bool, aoe_map::EnvironmentPageError> {
        if self.unit_step_clear(kind, from.tile_floor(), to.tile_floor())? {
            return Ok(true);
        }
        let radius = kind.terrain_radius();
        if kind.is_naval() {
            return Ok(false);
        }
        let ground = |point: WorldPosition| {
            self.unit_tile_passable(kind, point.tile_floor(), &|| false)
                .unwrap_or(false)
        };
        let deck = |point: WorldPosition| {
            self.on_bridge_corridor(point, radius)
                && (ground(point) || self.bridge_water_clear(point.tile_floor()))
        };
        // A body squeezed off a deck edge over water may always step back
        // onto ground or towards the deck's centre line, never further out.
        let stranded = !ground(from) && !deck(from);
        Ok(
            ((deck(from) && deck(to)) || (stranded && (ground(to) || self.near_deck(to))))
                && self.body_step_clear(kind, from, to),
        )
    }

    // Raster bridge links form a one-tile-wide continuous deck. On a diagonal
    // link its sides cross water tile corners: water there is not a solid wall.
    // Foundations/buildings are still checked independently above.
    pub(in crate::game_world::movement_step) fn bridge_water_clear(&self, tile: TileCoord) -> bool {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return false;
        };
        !overlay.blocks_tile(tile)
            && generator
                .water_at_with_cancel(tile, &|| false)
                .ok()
                .flatten()
                .is_some_and(|water| water != aoe_map::WaterKind::None)
            && generator
                .walk_at_with_cancel(tile, &|| false)
                .ok()
                .flatten()
                .is_some_and(|cell| cell.node.is_none_or(|n| !overlay.blocks_node(n)))
    }

    pub(in crate::game_world::movement_step) fn on_bridge_corridor(
        &self,
        at: WorldPosition,
        radius: i32,
    ) -> bool {
        let Terrain::Map { overlay, .. } = &self.terrain else {
            return false;
        };
        let here = at.tile_floor();
        let margin = i128::from(512 - radius);
        for y in -1..=1 {
            for x in -1..=1 {
                let from = TileCoord::new(here.x + x, here.y + y);
                let Some(mask) = overlay.bridge_connections(from) else {
                    continue;
                };
                let Ok(start) = WorldPosition::from_tile_center(from) else {
                    continue;
                };
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if mask & (1 << ((dy + 1) * 3 + dx + 1)) == 0 {
                            continue;
                        }
                        let to = TileCoord::new(from.x + dx, from.y + dy);
                        if overlay.bridge_edge(from, to) != Some(true) {
                            continue;
                        }
                        let vx = i128::from(dx * 1024);
                        let vy = i128::from(dy * 1024);
                        let px = i128::from(at.x - start.x);
                        let py = i128::from(at.y - start.y);
                        let len = vx * vx + vy * vy;
                        let dot = px * vx + py * vy;
                        if len > 0
                            && dot >= 0
                            && dot <= len
                            && (px * vy - py * vx).pow(2) <= margin * margin * len
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

type Fraction = (i128, i128);
fn less(a: Fraction, b: Fraction) -> bool {
    a.0 * b.1 < b.0 * a.1
}
fn clip(
    origin: i128,
    delta: i128,
    bounds: (i128, i128),
    interval: &mut (Fraction, Fraction),
) -> bool {
    if delta == 0 {
        return bounds.0 <= origin && origin <= bounds.1;
    }
    let first = ((bounds.0 - origin) * delta.signum(), delta.abs());
    let last = ((bounds.1 - origin) * delta.signum(), delta.abs());
    let (first, last) = if less(first, last) {
        (first, last)
    } else {
        (last, first)
    };
    if less(interval.0, first) {
        interval.0 = first;
    }
    if less(last, interval.1) {
        interval.1 = last;
    }
    !less(interval.1, interval.0)
}

impl GameWorld {
    pub(in crate::game_world::movement_step) fn bridge_body_sweep_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        let Terrain::Map { overlay, .. } = &self.terrain else {
            return true;
        };
        if kind.is_naval()
            || (overlay.bridge_connections(from.tile_floor()).is_none()
                && overlay.bridge_connections(to.tile_floor()).is_none())
            || !self.bridge_water_clear(from.tile_floor())
            || !self.bridge_water_clear(to.tile_floor())
        {
            return true;
        }
        // Shore approaches also use the raster deck's terminal tile caps.
        // Existing body/tile checks cover those entries; the strip-union
        // proof applies once both endpoints lie on the continuous links.
        let radius = kind.terrain_radius();
        if !self.on_bridge_corridor(from, radius) || !self.on_bridge_corridor(to, radius) {
            return true;
        }
        let here = from.tile_floor();
        let margin = i128::from(512 - radius);
        let velocity = (i128::from(to.x - from.x), i128::from(to.y - from.y));
        let mut intervals = Vec::new();
        // A physical step is at most half a tile. Only neighbouring deck links
        // can support any part of it, even when the full bridge is very long.
        for y in -1..=1 {
            for x in -1..=1 {
                let tile = TileCoord::new(here.x + x, here.y + y);
                let Some(mask) = overlay.bridge_connections(tile) else {
                    continue;
                };
                let Ok(start) = WorldPosition::from_tile_center(tile) else {
                    continue;
                };
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        // A shore tile has no mask: its incoming link is
                        // stored only on the deck. Retain both directions.
                        if (dx == 0 && dy == 0)
                            || mask & (1 << ((dy + 1) * 3 + dx + 1)) == 0
                            || overlay.bridge_edge(tile, TileCoord::new(tile.x + dx, tile.y + dy))
                                != Some(true)
                        {
                            continue;
                        }
                        let (vx, vy) = (i128::from(dx * 1024), i128::from(dy * 1024));
                        let length = vx * vx + vy * vy;
                        let (px, py) = (i128::from(from.x - start.x), i128::from(from.y - start.y));
                        // Floor the square root to inset conservatively; all interval
                        // comparisons stay rational and never rely on sampled points.
                        let width = margin * length.isqrt();
                        let mut interval = ((0, 1), (1, 1));
                        if clip(
                            px * vx + py * vy,
                            velocity.0 * vx + velocity.1 * vy,
                            (0, length),
                            &mut interval,
                        ) && clip(
                            px * vy - py * vx,
                            velocity.0 * vy - velocity.1 * vx,
                            (-width, width),
                            &mut interval,
                        ) {
                            intervals.push(interval);
                        }
                    }
                }
            }
        }
        intervals.sort_unstable_by(|a, b| (a.0.0 * b.0.1).cmp(&(b.0.0 * a.0.1)));
        let mut covered = (0, 1);
        for (low, high) in intervals {
            if less(covered, low) {
                return false;
            }
            if less(covered, high) {
                covered = high;
            }
            if !less(covered, (1, 1)) {
                return true;
            }
        }
        false
    }
}

impl GameWorld {
    /// Where oncoming friendly bodies blocked for `blocked` ticks may pass
    /// through each other in a passage at most one tile wide: members of a
    /// group after 16 ticks; anyone on a bridge deck, and those who walk alone
    /// on land, after 48.
    pub(in crate::game_world::movement_step) fn passing_lane(
        &self,
        index: usize,
        at: WorldPosition,
        blocked: u16,
    ) -> bool {
        let unit = &self.units[index];
        if self.near_deck(at) {
            return blocked >= 48;
        }
        (unit.formation.is_some() || blocked >= 48 && !unit.state.kind.is_naval())
            && self.narrow_passage(unit.state.kind, at)
    }

    /// Whether the tile under `at` is a passage one tile wide: two solid tiles
    /// face each other across it, straight or over a corner. Beside a single
    /// building or tree there is room to walk round.
    pub(in crate::game_world::movement_step) fn narrow_passage(
        &self,
        kind: crate::UnitKind,
        at: WorldPosition,
    ) -> bool {
        let here = at.tile_floor();
        let solid = |x: i32, y: i32| {
            self.static_clearance(kind, aoe_core::TileCoord::new(here.x + x, here.y + y)) == 0
        };
        self.static_clearance(kind, here) <= 2
            && [(1, 0), (0, 1), (1, 1), (1, -1)]
                .into_iter()
                .any(|(x, y)| solid(x, y) && solid(-x, -y))
    }

    /// Squared distance from `at` to the nearest neighbouring deck link, as
    /// an exact fraction (numerator, link length squared).
    fn deck_offset(&self, at: WorldPosition) -> Option<(i128, i128)> {
        let Terrain::Map { overlay, .. } = &self.terrain else {
            return None;
        };
        let here = at.tile_floor();
        let masks = overlay.deck_window(here)?;
        let mut best: Option<(i128, i128)> = None;
        for y in -1..=1 {
            for x in -1..=1 {
                let mut mask = masks[((y + 1) * 3 + x + 1) as usize];
                if mask == 0 {
                    continue;
                }
                let from = TileCoord::new(here.x + x, here.y + y);
                let Ok(start) = WorldPosition::from_tile_center(from) else {
                    continue;
                };
                while mask != 0 {
                    let bit = mask.trailing_zeros() as i32;
                    mask &= mask - 1;
                    let (dx, dy) = (bit % 3 - 1, bit / 3 - 1);
                    let to = TileCoord::new(from.x + dx, from.y + dy);
                    // This cell already points at the other end. A second
                    // deck there must point back, a bank needs no mask.
                    if overlay
                        .bridge_connections(to)
                        .is_some_and(|reverse| reverse & (1 << (8 - bit)) == 0)
                    {
                        continue;
                    }
                    let (vx, vy) = (i128::from(dx * 1024), i128::from(dy * 1024));
                    let (px, py) = (i128::from(at.x - start.x), i128::from(at.y - start.y));
                    let (len, dot) = (vx * vx + vy * vy, px * vx + py * vy);
                    let offset = ((px * vy - py * vx).pow(2), len);
                    if len > 0
                        && dot >= 0
                        && dot <= len
                        && best.is_none_or(|b| offset.0 * b.1 < b.0 * offset.1)
                    {
                        best = Some(offset);
                    }
                }
            }
        }
        best
    }

    /// Within one tile of a deck link's centre line.
    pub(crate) fn near_deck(&self, at: WorldPosition) -> bool {
        self.deck_offset(at)
            .is_some_and(|(n, len)| n <= 1024 * 1024 * len)
    }

    /// A body pressed off a deck edge, overlapping water, may take any step
    /// that brings it closer to the deck's centre line, and nothing else.
    pub(in crate::game_world::movement_step) fn deck_recovery_step(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        !kind.is_naval()
            && !self.body_position_clear(kind, from)
            && match (self.deck_offset(from), self.deck_offset(to)) {
                (Some(a), Some(b)) => b.0 * a.1 < a.0 * b.1,
                _ => false,
            }
    }

    /// Where a body on a deck is heading: its formation target, otherwise its
    /// ordinary waypoint. `None` for a body without either (standing idle).
    pub(in crate::game_world::movement_step) fn deck_heading(
        &self,
        index: usize,
    ) -> Option<(i64, i64)> {
        let unit = &self.units[index];
        let target = self
            .formation_member_target(index)
            .or_else(|| unit.order.map(|order| order.waypoint))?;
        Some((
            i64::from(target.x) - i64::from(unit.state.position.x),
            i64::from(target.y) - i64::from(unit.state.position.y),
        ))
    }
}

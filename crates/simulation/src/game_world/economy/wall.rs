//! Walls and roads: a line of 1x1 segments laid by one order.
use super::{
    BuildingKind, EconomyError,
    placement::{distance_squared, perimeter},
};
use crate::{GameWorld, GameWorldError};
use aoe_core::{EntityId, PlayerId, TileCoord, TileLine, TileRect};
use std::collections::{BTreeMap, BTreeSet};

/// Exact nearest laid tile of a line. Monotonic raster coordinates put every subrange
/// inside the rectangle of its endpoints, so a distant half can be skipped.
fn nearest_segment(tiles: &[TileCoord], tile: TileCoord, open: &[usize]) -> usize {
    fn lower_bound(
        tiles: &[TileCoord],
        tile: TileCoord,
        open: &[usize],
        (first, last): (usize, usize),
    ) -> (u64, usize) {
        let (a, b) = (tiles[open[first]], tiles[open[last]]);
        let nearest = TileCoord::new(
            tile.x.clamp(a.x.min(b.x), a.x.max(b.x)),
            tile.y.clamp(a.y.min(b.y), a.y.max(b.y)),
        );
        (distance_squared(tile, nearest), open[first])
    }

    fn search(
        tiles: &[TileCoord],
        tile: TileCoord,
        open: &[usize],
        (first, last): (usize, usize),
        bound: (u64, usize),
        best: &mut (u64, usize),
    ) {
        if bound >= *best {
            return;
        }
        if first == last {
            *best = bound;
            return;
        }
        let mid = first + (last - first) / 2;
        let a = (first, mid);
        let b = (mid + 1, last);
        let (a_dist, b_dist) = (
            lower_bound(tiles, tile, open, a),
            lower_bound(tiles, tile, open, b),
        );
        if a_dist <= b_dist {
            search(tiles, tile, open, a, a_dist, best);
            search(tiles, tile, open, b, b_dist, best);
        } else {
            search(tiles, tile, open, b, b_dist, best);
            search(tiles, tile, open, a, a_dist, best);
        }
    }

    let range = (0, open.len() - 1);
    let mut best = (u64::MAX, open[0]);
    search(
        tiles,
        tile,
        open,
        range,
        lower_bound(tiles, tile, open, range),
        &mut best,
    );
    best.1
}

/// Is every tile `around` a site on ground already found cut off: one of its
/// tiles, or one step away from it? A cliff between two tiles joins nothing.
pub(in crate::game_world) fn all_cut(
    around: &[TileCoord],
    cut: &BTreeSet<TileCoord>,
    crossable: impl Fn(TileCoord, TileCoord) -> bool,
) -> bool {
    around.iter().all(|&near| {
        cut.contains(&near)
            || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(x, y)| {
                let beside = TileCoord::new(near.x + x, near.y + y);
                cut.contains(&beside) && crossable(near, beside)
            })
    })
}

impl GameWorld {
    /// Lay 1x1 wall or road segments along `from..=to` and send the builders to
    /// the nearest segments. A wall skips the tiles where no segment fits and
    /// pays for the others, refused when there are none; a road, which is there
    /// to join its two ends, is laid whole or not at all.
    /// Returns the segment ids in line order.
    /// With `queued`, builders follow the segments in line order after existing work.
    pub fn issue_build_wall(
        &mut self,
        player: PlayerId,
        builders: &[EntityId],
        kind: BuildingKind,
        from: TileCoord,
        to: TileCoord,
        queued: bool,
    ) -> Result<Vec<EntityId>, EconomyError> {
        if !(kind.is_wall() || kind == BuildingKind::Road) {
            return Err(EconomyError::NotBuildable);
        }
        let builders = self.placement_builders(player, builders, false)?;
        let rect = |tile: TileCoord| TileRect::from_xywh(tile.x, tile.y, 1, 1);
        if ![from, to]
            .into_iter()
            .all(|tile| rect(tile).valid(self.config.width_tiles, self.config.height_tiles))
        {
            return Err(EconomyError::InvalidFootprint);
        }
        let line = TileLine::new(from, to).ok_or(EconomyError::InvalidFootprint)?;
        self.check_buildable(player, kind, 1)?;
        let laid = self.fitting_segments(player, &builders, kind, line, queued)?;
        let tiles = laid.iter().map(|&i| line.tile(i)).collect::<Vec<_>>();
        let cost = self.check_buildable(player, kind, tiles.len() as u32)?;
        self.check_foundation_funds(player, kind, from, cost)?;
        if self.next_entity_id.saturating_add(tiles.len() as u64) > u64::from(u32::MAX) + 1 {
            return Err(GameWorldError::EntityIdExhausted.into());
        }
        let plans = tiles
            .iter()
            .filter_map(|&tile| self.planned_at(player, tile))
            .collect::<BTreeSet<_>>();
        let placed = self.count_housing_once(|world| {
            let mut ids = Vec::with_capacity(tiles.len());
            for &tile in &tiles {
                match world.insert_building(player, kind, rect(tile), false) {
                    Ok(id) => ids.push(id),
                    Err(error) => {
                        for id in ids {
                            world.remove_building(id);
                        }
                        return Err(error);
                    }
                }
            }
            Ok(ids)
        });
        let ids = match placed {
            Ok(ids) => ids,
            Err(error) => {
                self.keep_plans(player, plans);
                return Err(error);
            }
        };
        self.route_metrics.wall_tiles_skipped += (line.count() - ids.len()) as u64;
        self.charge(player, cost);
        if builders.is_empty() {
            self.queue_foundations(&ids, None);
            self.drop_plans(player, plans);
            self.remember_changed_buildings();
            return Ok(ids);
        }
        let (open, blocked): (Vec<_>, Vec<_>) =
            (0..ids.len()).partition(|&segment| !self.foreign_foundation_blocker(ids[segment]));
        let blocked = blocked
            .into_iter()
            .map(|segment| ids[segment])
            .collect::<Vec<_>>();
        self.queue_foundations(&blocked, None);
        if open.is_empty() {
            self.drop_plans(player, plans);
            self.remember_changed_buildings();
            return Ok(ids);
        }
        if kind.is_wall() {
            let segment_at = |tile| laid.binary_search(&line.index_of(tile)?).ok();
            // Visit only the segments builders occupy. When a step leads to a
            // later segment it is visited again in the original placement order.
            let mut inside: BTreeMap<usize, Vec<EntityId>> = BTreeMap::new();
            for &id in &builders {
                if let Some(segment) = self
                    .unit(id)
                    .and_then(|u| segment_at(u.position.tile_floor()))
                {
                    inside.entry(segment).or_default().push(id);
                }
            }
            while let Some((segment, mut local)) = inside.pop_first() {
                local.sort_unstable();
                if open.binary_search(&segment).is_err() {
                    continue;
                }
                self.step_builders_aside(&local, ids[segment]);
                for id in local {
                    if let Some(next) = self
                        .unit(id)
                        .and_then(|u| segment_at(u.position.tile_floor()))
                        && next > segment
                    {
                        inside.entry(next).or_default().push(id);
                    }
                }
            }
        }
        let assigned = if queued {
            let targets = open.iter().map(|&segment| ids[segment]).collect::<Vec<_>>();
            self.assign_build_orders(&builders, &targets, true)
        } else {
            let mut any = false;
            for &builder in &builders {
                let tile = self.unit(builder).map_or(from, |u| u.position.tile_floor());
                let first = nearest_segment(&tiles, tile, &open);
                any |= self.assign_line(builder, &ids, &open, first);
            }
            any
        };
        if !assigned {
            self.count_housing_once(|world| {
                for id in &ids {
                    let _ = world.issue_cancel_construction(player, *id);
                }
            });
            self.keep_plans(player, plans);
            return Err(GameWorldError::Unreachable.into());
        }
        self.drop_plans(player, plans);
        self.remember_changed_buildings();
        Ok(ids)
    }

    /// Places on the line where a segment fits: explored open ground, or an own
    /// piece it replaces, that a builder can walk to. Refused when there is none,
    /// and for a road as soon as one tile does not fit.
    fn fitting_segments(
        &self,
        player: PlayerId,
        builders: &[EntityId],
        kind: BuildingKind,
        line: TileLine,
        queued: bool,
    ) -> Result<Vec<usize>, EconomyError> {
        let mut laid = Vec::with_capacity(line.count());
        let mut refusal = EconomyError::InvalidFootprint;
        // Ground no builder walks to. The next segments mostly stand beside the
        // same ground, so one search over the workers answers for all of them.
        let mut cut = BTreeSet::new();
        for (index, tile) in line.tiles().enumerate() {
            let footprint = TileRect::from_xywh(tile.x, tile.y, 1, 1);
            let fits = self
                .validate_explored_footprint(player, footprint)
                .and_then(|()| self.validate_footprint_ground(player, kind, footprint))
                .and_then(|()| {
                    let mut around = perimeter(footprint);
                    around.retain(|&near| self.tile_passable(near));
                    let known = all_cut(&around, &cut, |from, to| {
                        self.terrain.crossable(from, to, self.config)
                    });
                    let reach = if known {
                        Err(GameWorldError::Unreachable.into())
                    } else {
                        self.validate_foundation_reach(player, builders, footprint)
                    };
                    if let Err(EconomyError::Movement(GameWorldError::Unreachable)) = reach {
                        cut.extend(around);
                    }
                    reach
                });
            match fits {
                Ok(()) => {
                    laid.push(index);
                    // Refused as soon as the line outgrows the order or the stock.
                    self.validate_build_queue(builders, laid.len(), queued)?;
                    self.check_buildable(player, kind, laid.len() as u32)?;
                }
                Err(error) if !kind.is_wall() => return Err(error),
                Err(
                    error @ (EconomyError::InvalidFootprint
                    | EconomyError::UnexploredFootprint
                    | EconomyError::Movement(GameWorldError::Unreachable)),
                ) => refusal = error,
                Err(error) => return Err(error),
            }
        }
        if laid.is_empty() {
            return Err(refusal);
        }
        Ok(laid)
    }
}

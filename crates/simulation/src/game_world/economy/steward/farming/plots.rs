//! Find a workable plot in irregular clearings. Farms can share ground with
//! their owner's own units.
use super::{
    Budget, BuildingKind, EntityId, FARM_DROPOFF_DISTANCE_SQUARED, FarmSite, GameWorld, Snapshot,
    StewardWork, TileCoord, TileRect, farm_centre,
};

impl GameWorld {
    /// One bit per possible farm corner within the same six-tile delivery
    /// radius used for a mill repair. A town can have hundreds of buildings.
    /// Remove all known overlaps before testing placement, not once per site.
    pub(super) fn fit_farm(
        &mut self,
        worker: EntityId,
        depot: TileRect,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let [fw, fh] = self.building_footprint(s.player, BuildingKind::Farm);
        let range = FARM_DROPOFF_DISTANCE_SQUARED.isqrt() as i32 + 1;
        let width = (depot.width() + 2 * range).min(31);
        let height = (depot.height() + 2 * range).min(31);
        let x = depot.min.x - range - fw / 2;
        let y = depot.min.y - range - fh / 2;
        let mut clear = [(1_u32 << width) - 1; 32];
        for b in &s.buildings {
            let r = b.footprint;
            let x0 = (r.min.x - fw + 1 - x).max(0);
            let x1 = (r.max.x - x).min(width);
            let y0 = (r.min.y - fh + 1 - y).max(0);
            let y1 = (r.max.y - y).min(height);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let mask = ((1_u32 << x1) - 1) ^ ((1_u32 << x0) - 1);
            for row in &mut clear[y0 as usize..y1 as usize] {
                *row &= !mask;
            }
        }
        let mut choices = Vec::new();
        for j in 0..height {
            let mut bits = clear[j as usize];
            while bits != 0 {
                let i = bits.trailing_zeros() as i32;
                bits &= bits - 1;
                let corner = TileCoord::new(x + i, y + j);
                let centre = TileCoord::new(corner.x + fw / 2, corner.y + fh / 2);
                let distance = crate::game_world::economy::dropoff::ring_distance(depot, centre);
                if distance <= FARM_DROPOFF_DISTANCE_SQUARED {
                    choices.push((distance, corner.y, corner.x));
                }
            }
        }
        choices.sort_unstable();
        // One survey uses the same terrain until one order succeeds.
        // Unknown tiles have no bit. A refused tile closes every plot
        // that would cover it. Only a clear rectangle pays full validation.
        let mut known = [0_u64; 64];
        let caches = width + fw <= 64 && height + fh <= 64 && fw > 0 && fh > 0;
        'corner: for (_, cy, cx) in choices {
            let (left, top) = (cx - x, cy - y);
            if caches && clear[top as usize] & (1_u32 << left) == 0 {
                continue;
            }
            budget.site(work);
            let tile = TileCoord::new(cx, cy);
            let rect = TileRect::from_xywh(cx, cy, fw, fh);
            if caches {
                if !rect.valid(self.config.width_tiles, self.config.height_tiles)
                    || !s.home.covers(rect, 0)
                {
                    continue;
                }
                for v in top..top + fh {
                    for u in left..left + fw {
                        let bit = 1_u64 << u;
                        if known[v as usize] & bit != 0 {
                            continue;
                        }
                        let at = TileCoord::new(x + u, y + v);
                        if self.visibility(s.player, at) == crate::TileVisibility::Unexplored
                            || self.building_at_for(s.player, at).is_some()
                            || !self.tile_passable(at)
                            || !self.field_clear(s.player, at)
                        {
                            let lo = (u + 1 - fw).max(0);
                            let hi = (u + 1).min(width);
                            let closed = ((1_u32 << hi) - 1) ^ ((1_u32 << lo) - 1);
                            for row in &mut clear
                                [(v + 1 - fh).max(0) as usize..(v + 1).min(height) as usize]
                            {
                                *row &= !closed;
                            }
                            continue 'corner;
                        }
                        known[v as usize] |= bit;
                    }
                }
            }
            if matches!(
                self.steward_farm_site(worker, BuildingKind::Farm, tile, s, budget, work),
                FarmSite::Placed
            ) {
                return true;
            }
        }
        false
    }

    /// Small footprints touch just a few collision cells. The unit
    /// chunks they lie in can hold a whole town or an army. Corpses and
    /// embarked troops have already left the collision cells.
    fn plot_occupied(&self, rect: TileRect) -> bool {
        (rect.min.y..rect.max.y).any(|y| {
            (rect.min.x..rect.max.x).any(|x| {
                let at = TileCoord::new(x, y);
                self.collisions.crowd(at, false).len() != 0
                    || self.collisions.crowd(at, true).len() != 0
            })
        })
    }

    /// A farm is walkable even while being sown. A villager waiting
    /// on the new plot, or a soldier passing through, need not exclude
    /// every field containing that tile. Keep clear of other players.
    fn field_clear(&self, player: aoe_core::PlayerId, at: TileCoord) -> bool {
        self.collisions
            .crowd(at, false)
            .chain(self.collisions.crowd(at, true))
            .all(|id| self.unit(id).is_some_and(|u| u.player == player))
    }

    pub(super) fn steward_farm_site(
        &mut self,
        worker: EntityId,
        kind: BuildingKind,
        tile: TileCoord,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> FarmSite {
        let [fw, fh] = self.building_footprint(s.player, kind);
        let rect = TileRect::from_xywh(tile.x, tile.y, fw, fh);
        // Clearings in fit_farm already exclude every building in
        // the snapshot. Reject the common occupied slot by looking up
        // its centre. Placement still checks the entire footprint,
        // including private plans and other players' buildings.
        if !rect.valid(self.config.width_tiles, self.config.height_tiles)
            || self.building_at_for(s.player, farm_centre(rect)).is_some()
            || !s.home.covers(rect, 0)
            || self.validate_explored_footprint(s.player, rect).is_err()
            || self
                .validate_building_placement(s.player, kind, tile)
                .is_err()
            || !self.steward_site_walkable(worker, rect, s)
        {
            return FarmSite::Never;
        }
        let occupied = self.plot_occupied(rect);
        if occupied {
            if kind != BuildingKind::Farm
                || kind.collision_rect(rect, false).is_some()
                || !(rect.min.y..rect.max.y).all(|y| {
                    (rect.min.x..rect.max.x)
                        .all(|x| self.field_clear(s.player, TileCoord::new(x, y)))
                })
            {
                return FarmSite::Later;
            }
        }
        // A worker keeping its load cannot take a new construction
        // job here. Check before spending, moving bystanders and refunding.
        // Recovery at a new drop-off still follows the steward's rule.
        if self.steward_protects_builder_load(worker, kind) {
            return FarmSite::Later;
        }
        if !budget.order(work) {
            return FarmSite::Later;
        }
        let placed = self.issue_build(s.player, &[worker], kind, tile, false);
        if let Ok(id) = placed {
            if let Some(building) = self.building(id) {
                s.buildings.push(building.into_owned());
            }
            return FarmSite::Placed;
        }
        FarmSite::Never
    }
}

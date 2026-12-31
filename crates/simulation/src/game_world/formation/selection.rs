mod posture;
use super::*;
pub use posture::GroupProbe;

impl GameWorld {
    pub(crate) fn validate_group_order_size(count: usize) -> Result<(), EconomyError> {
        if count == 0 || count > MAX_FORMATION_MEMBERS {
            return Err(EconomyError::OrderTooLarge);
        }
        Ok(())
    }

    pub(crate) fn canonical_group_selection(
        ids: &[EntityId],
    ) -> Result<Vec<EntityId>, EconomyError> {
        Self::validate_group_order_size(ids.len())?;
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        if ids.windows(2).any(|p| p[0] == p[1]) {
            return Err(EconomyError::OrderTooLarge);
        }
        Ok(ids)
    }

    pub(crate) fn formation_members(
        &self,
        player: PlayerId,
        ids: &[EntityId],
    ) -> Result<(Vec<EntityId>, WorldPosition), EconomyError> {
        let mut ids = Self::canonical_group_selection(ids)?;
        // A selection is sent as the player saw it; a member that fell before
        // the order arrived is left out rather than refusing the whole army.
        ids.retain(|&id| self.unit(id).is_some_and(|u| u.hp > 0) && !self.is_deserter(id));
        if ids.is_empty() {
            return Err(EconomyError::UnknownEntity);
        }
        let mut x = 0_i64;
        let mut y = 0_i64;
        for &id in &ids {
            let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
            if unit.player != player {
                return Err(EconomyError::NotOwner);
            }
            if self.embarked(id) {
                return Err(EconomyError::InvalidTarget);
            }
            if !takes_a_slot(unit.kind) {
                return Err(EconomyError::WrongUnitKind);
            }
            x += i64::from(unit.position.x);
            y += i64::from(unit.position.y);
        }
        let centroid =
            WorldPosition::new((x / ids.len() as i64) as i32, (y / ids.len() as i64) as i32);
        Ok((ids, centroid))
    }

    /// Each member's group: members mutually reachable with the group's first
    /// member, in member order. One batched closure per group, and an army
    /// split by a wall or a river forms only a few groups.
    fn reach_groups(
        &self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        tiles: &[aoe_core::TileCoord],
    ) -> Result<Vec<Option<u32>>, EconomyError> {
        let mut groups = vec![None; tiles.len()];
        let mut group = 0;
        while let Some(rep) = groups.iter().position(Option::is_none) {
            let back = self.land_reachable_each(player, bucket, tiles[rep], tiles)?;
            let there = self.land_reachable_from_each(player, bucket, tiles, tiles[rep])?;
            for (n, slot) in groups.iter_mut().enumerate() {
                if slot.is_none() && (n == rep || (back[n] && there[n])) {
                    *slot = Some(group);
                }
            }
            group += 1;
        }
        Ok(groups)
    }

    pub(crate) fn formation_origin(
        &self,
        ids: &[EntityId],
        centroid: WorldPosition,
    ) -> Result<WorldPosition, EconomyError> {
        let bucket = self.formation_bucket(ids);
        let player = self.unit(ids[0]).ok_or(EconomyError::UnknownEntity)?.player;
        // For a distant objective use the centre if it is on the
        // ground of its nearest member. A convex hull can also contain
        // a wall, a lake or another island. Rally on the member then.
        let local_muster = self.formations.assembling
            && !self.vision.human_seats.contains(&player)
            && !self.watched_tile(centroid.tile_floor())
            && ids.iter().all(|id| {
                let u = &self.units[self.lookup[id]].state;
                path::squared(u.position, centroid) <= (12_i64 * 1024).pow(2)
                    && !u.kind.is_naval()
                    && u.kind != crate::UnitKind::Villager
            });
        if (local_muster || self.army_objective(player, centroid))
            && ids.iter().all(|id| {
                !self.watched_tile(self.units[self.lookup[id]].state.position.tile_floor())
            })
            && let Some((distance, _, u)) = ids
                .iter()
                .map(|&id| {
                    let u = &self.units[self.lookup[&id]].state;
                    (path::squared(u.position, centroid), id, u)
                })
                .min_by_key(|&(distance, id, _)| (distance, id))
            && self.body_position_clear(u.kind, u.position)
        {
            let at = centroid.tile_floor();
            if distance <= 1024_i64.pow(2)
                && self.body_position_clear(u.kind, centroid)
                && self.building_step_clear(u.position.tile_floor(), at)
                && matches!(
                    self.unit_position_step_clear(u.kind, u.position, centroid),
                    Ok(true)
                )
            {
                return Ok(centroid);
            }
            return Ok(u.position);
        }
        // The army starts in the land region most of its members stand in: a
        // spread selection's centroid can fall in a sealed pocket (the middle
        // of a village), and an order from there reached nothing.
        let walkable = self
            .unit_step_clear(
                UnitKind::Militia,
                centroid.tile_floor(),
                centroid.tile_floor(),
            )
            .map_err(GameWorldError::Environment)?
            && self.building_step_clear(centroid.tile_floor(), centroid.tile_floor());
        let tiles = ids
            .iter()
            .map(|&id| self.unit(id).map(|unit| unit.position.tile_floor()))
            .collect::<Option<Vec<_>>>()
            .ok_or(EconomyError::UnknownEntity)?;
        // Each direction from one closure per start region, not per member:
        // per-member closures cost 150 s for one order on a 100k map (#865).
        let mutual = |at: aoe_core::TileCoord| -> Result<bool, EconomyError> {
            Ok(self
                .land_reachable_each(player, bucket, at, &tiles)?
                .into_iter()
                .all(|back| back)
                && self.land_reachable_from_all(player, bucket, &tiles, at)?)
        };
        if walkable && mutual(centroid.tile_floor())? {
            return Ok(centroid);
        }
        // When the centroid is blocked or isolated but all members share
        // reachable ground, their nearest member is the same answer as a
        // complete component census. Keep this common cold-map case local.
        let first = self
            .unit(ids[0])
            .ok_or(EconomyError::UnknownEntity)?
            .position
            .tile_floor();
        let shared = self.land_reachable(player, bucket, first, first)? && mutual(first)?;
        // Members grouped by mutual reachability, not by component ids:
        // asking for a component id builds the whole map's region layer,
        // 125 s on the first such order of a 100k-unit map (#865 ladder).
        let member_regions = if shared || !self.has_route_navigation() {
            None
        } else {
            Some(self.reach_groups(player, bucket, &tiles)?)
        };
        let region = member_regions.as_deref().and_then(majority_region);
        let centroid_in = |region: u32| -> Result<bool, EconomyError> {
            let groups = member_regions.as_deref().unwrap_or_default();
            let Some(rep) = groups.iter().position(|&g| g == Some(region)) else {
                return Ok(false);
            };
            let c = centroid.tile_floor();
            Ok(self.land_reachable(player, bucket, tiles[rep], c)?
                && self.land_reachable(player, bucket, c, tiles[rep])?)
        };
        if !shared && walkable && region.map_or(Ok(true), centroid_in)? {
            return Ok(centroid);
        }
        let mut nearest = None;
        for (n, &id) in ids.iter().enumerate() {
            let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
            if region.is_some() && member_regions.as_ref().map(|r| r[n]) != Some(region) {
                continue;
            }
            let dx = i64::from(unit.position.x) - i64::from(centroid.x);
            let dy = i64::from(unit.position.y) - i64::from(centroid.y);
            let key = (dx * dx + dy * dy, id, unit.position);
            if nearest
                .as_ref()
                .is_none_or(|best: &(i64, EntityId, WorldPosition)| {
                    (key.0, key.1) < (best.0, best.1)
                })
            {
                nearest = Some(key);
            }
        }
        nearest
            .map(|(_, _, point)| point)
            .or_else(|| {
                ids.first()
                    .and_then(|&id| self.unit(id))
                    .map(|u| u.position)
            })
            .ok_or(EconomyError::UnknownEntity)
    }

    /// The frontier layout when the caller already asked the regions: `known`
    /// is `Some(frontier)` for a destination proven unreachable, so neither
    /// the reachability query nor the frontier walk runs twice (#978: an
    /// attack move to unreachable ground walked the frontier in
    /// `formation_leg` and again here, 36.6M of the scoreboard's 113M of
    /// orders a tick).
    pub(crate) fn formation_goal_from(
        &self,
        player: PlayerId,
        origin: WorldPosition,
        destination: WorldPosition,
        form: Formation,
        ids: &[EntityId],
        known: Option<Option<aoe_core::TileCoord>>,
    ) -> Result<WorldPosition, EconomyError> {
        let bucket = self.formation_bucket(ids);
        if known.is_none() && self.strategic_leg(player, origin, destination) {
            return Ok(destination);
        }
        let frontier = match known {
            Some(frontier) => frontier,
            None => {
                if !self.has_route_navigation()
                    || self.land_reachable(
                        player,
                        bucket,
                        origin.tile_floor(),
                        destination.tile_floor(),
                    )?
                {
                    return Ok(destination);
                }
                self.land_frontier(
                    player,
                    bucket,
                    origin.tile_floor(),
                    destination.tile_floor(),
                )?
            }
        };
        let Some(tile) = frontier else {
            return Ok(destination);
        };
        let frontier = WorldPosition::from_tile_center(tile).unwrap_or(destination);
        let heading = WorldPosition::new(frontier.x - origin.x, frontier.y - origin.y);
        let gap = self.block_gap(form, ids);
        let slots: Vec<_> = layout::slots(form, ids.len())
            .into_iter()
            .map(|p| WorldPosition::new(p.x * gap / 1040, p.y * gap / 1040))
            .collect();
        let largest = ids
            .iter()
            .map(|id| self.units[self.lookup[id]].state.kind)
            .max_by_key(|kind| kind.collision_radius())
            .unwrap_or(UnitKind::Militia);
        let extent = slots
            .iter()
            .map(|p| i64::from(p.x.abs()) + i64::from(p.y.abs()))
            .max()
            .unwrap_or(0);
        let distance = path::distance(origin, frontier);
        // A retreat translates one rigid layout. Rotate it once and test
        // the last blocked slot first at the next half-tile step. Preserve
        // slot order for the reachability query on an open layout.
        let rotation = layout::Rotation::new(heading);
        let offsets: Vec<_> = slots
            .into_iter()
            .map(|p| rotation.oriented(WorldPosition::new(0, 0), p))
            .collect();
        let mut tiles = Vec::with_capacity(offsets.len());
        let mut blocker = None;
        for retreat in 0..=(extent + i64::from(gap)) / 512 {
            let anchor = path::step(
                frontier,
                origin,
                (retreat * 512).min(distance).min(i64::from(i32::MAX)) as i32,
            );
            let point = |p: WorldPosition| {
                WorldPosition::new(anchor.x.saturating_add(p.x), anchor.y.saturating_add(p.y))
            };
            let open =
                |p| self.config.valid_map_position(p) && self.body_position_clear(largest, p);
            if blocker.is_none_or(|i: usize| open(point(offsets[i]))) {
                tiles.clear();
                let previous = blocker.take();
                for (i, &offset) in offsets.iter().enumerate() {
                    let p = point(offset);
                    if previous != Some(i) && !open(p) {
                        blocker = Some(i);
                        break;
                    }
                    tiles.push(p.tile_floor());
                }
                if blocker.is_none()
                    && self
                        .land_reachable_each(player, bucket, origin.tile_floor(), &tiles)?
                        .into_iter()
                        .all(|reached| reached)
                {
                    return Ok(anchor);
                }
            }
            if anchor == origin {
                break;
            }
        }
        Ok(frontier)
    }

    pub(super) fn formation_bucket(&self, ids: &[EntityId]) -> aoe_map::LandBucket {
        ids.iter()
            .filter_map(|id| self.unit(*id))
            .filter_map(|unit| aoe_map::LandBucket::for_radius(unit.kind.collision_radius()))
            .max()
            .unwrap_or(aoe_map::LandBucket::Small)
    }

    /// The ranks of a line fill from the front, so nobody has to pass a comrade
    /// who stands. In the other formations a late man walks between them.
    pub(super) fn block_gap(&self, form: Formation, ids: &[EntityId]) -> i32 {
        if form == Formation::Line {
            return self.mean_gap(ids);
        }
        let gap = self.formation_gap(ids);
        let radius = |id| self.units[self.lookup[id]].state.kind.collision_radius();
        gap + 2 * ids.iter().map(radius).max().unwrap_or(0)
    }

    /// The ground a man of the army takes on average, as the side of a square.
    /// In a narrow place it spaces the files: by the widest body a few rams
    /// drew two hundred swordsmen out into four files of fifty.
    fn mean_gap(&self, ids: &[EntityId]) -> i32 {
        let area = |id: &EntityId| i64::from(self.formation_gap(std::slice::from_ref(id))).pow(2);
        let total: i64 = ids.iter().map(area).sum();
        (total / ids.len().max(1) as i64).isqrt() as i32
    }

    /// Men stand side by side with room for one step between them.
    pub(super) fn formation_gap(&self, ids: &[EntityId]) -> i32 {
        let (diameter, step) = ids.iter().fold((0, 0), |(diameter, step), id| {
            let unit = self.units[self.lookup[id]].state;
            let (speed, denominator) = self.movement_speed(unit.kind, unit.player);
            (
                diameter.max(unit.kind.collision_radius() * 2),
                step.max(speed.div_ceil(denominator).min(512) as i32),
            )
        });
        diameter + step + 16
    }
}

/// Whether units of this kind march in army formations. Workers, managers
/// and ships walk alone.
pub(super) fn takes_a_slot(kind: UnitKind) -> bool {
    !kind.is_naval()
        && !matches!(
            kind,
            UnitKind::Villager
                | UnitKind::Vassal
                | UnitKind::Steward
                | UnitKind::Governor
                | UnitKind::Abbot
                | UnitKind::Ranger
                | UnitKind::Admiral
                | UnitKind::Merchant
                | UnitKind::King
                | UnitKind::Pioneer
                | UnitKind::Chancellor
                | UnitKind::Marshal
                | UnitKind::HighAdmiral
                | UnitKind::Spymaster
                | UnitKind::HighChaplain
                | UnitKind::MasterOfCoin
        )
}

/// The group holding most members (ties: the earliest group), or `None` when
/// no member belongs to one.
fn majority_region(regions: &[Option<u32>]) -> Option<u32> {
    let mut counts = BTreeMap::<u32, usize>::new();
    for region in regions.iter().flatten() {
        *counts.entry(*region).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(region, _)| region)
}

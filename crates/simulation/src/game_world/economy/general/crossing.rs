//! An army at water no road crosses: its Engineers lay a bridge and the march
//! goes on (#1642). One order of the General is enough, however many rivers
//! lie in the way.
use super::*;
use crate::{BuildingKind, EconomyError, Terrain};
use aoe_core::{BridgeSpan, Crossing, TileCoord, TileRect};
use aoe_map::WaterKind;

/// Tiles around the bank an army reached in which a bridge is looked for.
const SEARCH_TILES: i32 = 24;
/// Armed enemies this close to either end keep the Engineers back.
const GUARD_TILES: i32 = 8;
/// Seconds between two looks while an army waits at the bank.
const RETRY_SECONDS: u64 = 3;
/// Idle Engineers this close to a General leave with his army.
const ENLIST_TILES: i32 = 24;
/// Straight and diagonal, as roads look for theirs.
const DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// What the water near the bank allows.
enum Site {
    /// No water lies toward the goal: a wall or a cliff ends this march.
    Dry,
    /// Water, and no known place that takes a bridge.
    Closed,
    At(TileCoord, TileCoord),
}

impl GameWorld {
    /// The army stands as near `goal` as its legs carry it. True while the
    /// march is not over: a bridge is being laid, or the army waits to lay one.
    pub(super) fn bridge_the_way(
        &mut self,
        general: GameUnit,
        goal: WorldPosition,
        changed: &mut Vec<EntityId>,
        work: &mut GeneralWork,
    ) -> bool {
        let army = &self.economy.generals.armies[&general.id];
        let told = army.crossing;
        let engineers: Vec<EntityId> = army
            .members
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|u| u.kind == UnitKind::Engineer && u.hp > 0 && !self.embarked(u.id))
            .map(|u| u.id)
            .collect();
        if engineers.iter().any(|&id| self.laying_a_bridge(id)) {
            return self.tell_crossing(general.id, Some(Crossing::Laying));
        }
        if told == Some(Crossing::Laying) {
            // Done or lost: the army goes on as far as the land now carries it.
            return self.resume_march(general.id, goal);
        }
        if self.tick.0 < army.crossing_after {
            return told.is_some();
        }
        let Some(bucket) = aoe_map::LandBucket::for_radius(general.kind.collision_radius()) else {
            return false;
        };
        let from = self
            .route_origin(general.kind, general.position)
            .tile_floor();
        let to = goal.tile_floor();
        if !self.has_route_navigation()
            || self
                .land_reachable(general.player, bucket, from, to)
                .unwrap_or(true)
        {
            // Somebody else opened the way an army waits for.
            return told.is_some() && self.resume_march(general.id, goal);
        }
        if let Some((site, ends)) = self.unfinished_bridge(general.player, bucket, from)
            && !engineers.is_empty()
        {
            if ends
                .iter()
                .any(|&end| self.bank_guarded(general.player, end))
            {
                return self.wait_at_bank(general.id, Crossing::Enemies);
            }
            work.orders += 1;
            if self
                .issue_construct(general.player, &engineers, site)
                .is_ok()
            {
                changed.extend(&engineers);
                return self.tell_crossing(general.id, Some(Crossing::Laying));
            }
        }
        let (bank, far) = match self.crossing_site(general.player, bucket, from, to) {
            Site::Dry => {
                self.tell_crossing(general.id, None);
                return false;
            }
            Site::Closed => {
                self.tell_crossing(general.id, Some(Crossing::NoPlace));
                return false;
            }
            Site::At(bank, far) => (bank, far),
        };
        if engineers.is_empty() {
            self.tell_crossing(general.id, Some(Crossing::NoEngineer));
            return false;
        }
        if self.bank_guarded(general.player, bank) || self.bank_guarded(general.player, far) {
            return self.wait_at_bank(general.id, Crossing::Enemies);
        }
        work.orders += 1;
        match self.issue_build_bridge(general.player, &engineers, bank, far, false) {
            Ok(_) => {
                self.economy.generals.bridges += 1;
                changed.extend(&engineers);
                self.tell_crossing(general.id, Some(Crossing::Laying))
            }
            Err(EconomyError::InsufficientResources) => {
                self.wait_at_bank(general.id, Crossing::NoMaterials)
            }
            Err(_) => {
                self.tell_crossing(general.id, Some(Crossing::NoPlace));
                false
            }
        }
    }

    /// A bridge begun near the army and left: finished before another starts.
    fn unfinished_bridge(
        &self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        from: TileCoord,
    ) -> Option<(EntityId, [TileCoord; 2])> {
        self.player_buildings_of(player, BuildingKind::Bridge)
            .filter(|b| !b.is_complete())
            .filter_map(|b| {
                let span = b.bridge_span?;
                let ends = [span.from, span.to];
                let near = ends.iter().map(|&end| apart(from, end)).min()?;
                let open =
                    |&end: &TileCoord| self.land_reachable(player, bucket, from, end) == Ok(true);
                (near <= SEARCH_TILES && ends.iter().any(open)).then_some((near, b.id, ends))
            })
            .min_by_key(|&(near, id, _)| (near, id))
            .map(|(_, id, ends)| (id, ends))
    }

    fn laying_a_bridge(&self, engineer: EntityId) -> bool {
        self.economy.builders.get(&engineer).is_some_and(|task| {
            self.building(task.building)
                .is_some_and(|b| b.kind == BuildingKind::Bridge && !b.is_complete())
        })
    }

    /// Always true, so a caller that waits can end on it.
    fn tell_crossing(&mut self, general: EntityId, crossing: Option<Crossing>) -> bool {
        if let Some(army) = self.economy.generals.armies.get_mut(&general) {
            army.crossing = crossing;
            army.crossing_after = 0;
        }
        true
    }

    fn wait_at_bank(&mut self, general: EntityId, why: Crossing) -> bool {
        let next = self.tick.0 + RETRY_SECONDS * u64::from(self.config.tick_hz);
        self.tell_crossing(general, Some(why));
        if let Some(army) = self.economy.generals.armies.get_mut(&general) {
            army.crossing_after = next;
        }
        true
    }

    fn resume_march(&mut self, general: EntityId, goal: WorldPosition) -> bool {
        let Some(army) = self.economy.generals.armies.get_mut(&general) else {
            return false;
        };
        let attack_move = army.owner_march.unwrap_or(false);
        // The same goal is a new order: the ground behind it has changed.
        army.destination = None;
        self.start_owner_general_move(general, goal, attack_move)
            .is_ok()
    }

    /// The shortest good place near the bank: one that opens the way to the
    /// goal before one that only leads closer, over the next river.
    fn crossing_site(
        &self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        from: TileCoord,
        goal: TileCoord,
    ) -> Site {
        let front = self
            .land_frontier(player, bucket, from, goal)
            .ok()
            .flatten()
            .unwrap_or(from);
        let mut spans = Vec::new();
        for y in front.y - SEARCH_TILES..=front.y + SEARCH_TILES {
            for x in front.x - SEARCH_TILES..=front.x + SEARCH_TILES {
                let bank = TileCoord::new(x, y);
                if !self.tile_on_map(bank) || !self.tile_passable(bank) {
                    continue;
                }
                for (dx, dy) in DIRECTIONS {
                    if dx * (goal.x - x) + dy * (goal.y - y) <= 0 {
                        continue;
                    }
                    if let Some(far) = self.far_bank(bank, (dx, dy)) {
                        spans.push((bank, far));
                    }
                }
            }
        }
        if spans.is_empty() {
            return Site::Dry;
        }
        let banks: Vec<_> = spans.iter().map(|&(bank, _)| bank).collect();
        let fars: Vec<_> = spans.iter().map(|&(_, far)| far).collect();
        let (Ok(near), Ok(known), Ok(open)) = (
            self.land_reachable_each(player, bucket, from, &banks),
            self.land_reachable_each(player, bucket, from, &fars),
            self.land_reachable_from_each(player, bucket, &fars, goal),
        ) else {
            return Site::Closed;
        };
        let mut sites: Vec<_> = spans
            .into_iter()
            .enumerate()
            .filter(|&(n, (bank, far))| {
                near[n] && !known[n] && (open[n] || apart(far, goal) < apart(bank, goal))
            })
            .map(|(n, (bank, far))| {
                let walk = apart(front, bank) + apart(far, goal);
                (!open[n], 3 * apart(bank, far) + walk, bank, far)
            })
            .collect();
        sites.sort_unstable_by_key(|&(closed, cost, bank, far)| {
            (closed, cost, bank.y, bank.x, far.y, far.x)
        });
        sites
            .into_iter()
            .find(|&(_, _, bank, far)| self.known_bridge_site(player, bank, far))
            .map_or(Site::Closed, |(_, _, bank, far)| Site::At(bank, far))
    }

    fn known_bridge_site(&self, player: PlayerId, bank: TileCoord, far: TileCoord) -> bool {
        self.bridge_site_valid(player, bank, far)
            && BridgeSpan::new(bank, far).is_some_and(|span| {
                span.tiles()
                    .into_iter()
                    .all(|tile| self.visibility(player, tile) != crate::TileVisibility::Unexplored)
            })
    }

    fn tile_on_map(&self, tile: TileCoord) -> bool {
        TileRect::from_xywh(tile.x, tile.y, 1, 1)
            .valid(self.config.width_tiles, self.config.height_tiles)
    }

    /// Land beyond the water that starts right beside `bank`.
    fn far_bank(&self, bank: TileCoord, (dx, dy): (i32, i32)) -> Option<TileCoord> {
        let Terrain::Map { generator, .. } = &self.terrain else {
            return None;
        };
        let step = |k: i32| TileCoord::new(bank.x + dx * k, bank.y + dy * k);
        let mut k = 1;
        loop {
            let tile = step(k);
            if !self.tile_on_map(tile) || (k > 1 && BridgeSpan::new(bank, tile).is_none()) {
                return None;
            }
            if self.tile_passable(tile) {
                return (k > 1).then_some(tile);
            }
            if generator
                .tile_at(tile)
                .is_none_or(|t| t.water == WaterKind::None)
            {
                return None;
            }
            k += 1;
        }
    }

    /// An armed enemy the player sees stands at this end of the bridge.
    fn bank_guarded(&self, player: PlayerId, tile: TileCoord) -> bool {
        let rect = TileRect::from_xywh(
            tile.x - GUARD_TILES,
            tile.y - GUARD_TILES,
            2 * GUARD_TILES + 1,
            2 * GUARD_TILES + 1,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        self.query(rect).0.into_iter().any(|u| {
            u.hp > 0
                && u.kind != UnitKind::Villager
                && self.is_enemy(player, u.player)
                && crate::unit_combat(u.kind).attack > 0
                && self.unit_visible_to(player, u.id)
        })
    }

    /// Engineers who stand idle near a General leave with his army. One its
    /// owner sent somewhere stays there until he is ordered with the General.
    pub(super) fn enlist_engineers(&mut self, general: EntityId) {
        let Some(commander) = self.unit(general) else {
            return;
        };
        let centre = commander.position.tile_floor();
        let rect = TileRect::from_xywh(
            centre.x - ENLIST_TILES,
            centre.y - ENLIST_TILES,
            2 * ENLIST_TILES + 1,
            2 * ENLIST_TILES + 1,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        for unit in self.query(rect).0 {
            if unit.kind == UnitKind::Engineer
                && unit.player == commander.player
                && !unit.moving
                && !unit.planning
                && !self.economy.builders.contains_key(&unit.id)
                && !self.economy.generals.manual.contains_key(&unit.id)
            {
                self.claim_general_unit(general, unit);
            }
        }
    }

    /// Engineers ordered together with a General join his army for good.
    pub(super) fn engineers_follow_order(&mut self, player: PlayerId, ids: &[EntityId]) {
        let Some(&general) = ids
            .iter()
            .find(|id| self.economy.generals.armies.contains_key(id))
        else {
            return;
        };
        for &id in ids {
            if let Some(unit) = self
                .unit(id)
                .filter(|u| u.kind == UnitKind::Engineer && u.player == player)
                && self.general_controller(id).is_none()
            {
                self.economy.generals.manual.remove(&id);
                self.claim_general_unit(general, unit);
            }
        }
    }
}

/// Tiles between two places when diagonals count as one.
fn apart(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

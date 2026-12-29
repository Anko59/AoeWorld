//! An army at water no road crosses: its Engineers lay a bridge and the march
//! goes on (#1642). One order of the General is enough, however many rivers
//! lie in the way.
mod bearings;
mod route;
use super::*;
use crate::{BuildingKind, EconomyError, Terrain};
use aoe_core::{BridgeSpan, Crossing, TileCoord, TileRect};
use aoe_map::WaterKind;

// Reserve a bounded pass each for route search and frontier fallback.
// A placement can inspect up to 42 cells several times and query units.
const PASS_WORK: u64 = 65_536;
const PLACEMENT_WORK: u64 = 128;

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
        let staged = army.routed.is_some_and(|leg| leg != goal);
        let engineers: Vec<EntityId> = army
            .members
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|u| u.kind == UnitKind::Engineer && u.hp > 0 && !self.embarked(u.id))
            .map(|u| u.id)
            .collect();
        let Some(bucket) = aoe_map::LandBucket::for_radius(general.kind.collision_radius()) else {
            return false;
        };
        let from = self
            .route_origin(general.kind, general.position)
            .tile_floor();
        let to = goal.tile_floor();
        let connected = !self.has_route_navigation()
            || self
                .land_reachable(general.player, bucket, from, to)
                .unwrap_or(true);
        let begun = army.bridge.and_then(|id| {
            let building = self.building(id)?;
            let span = building.bridge_span?;
            if building.is_complete() || building.player != general.player {
                return None;
            }
            // A retarget can still need the bridge paid for on the last
            // order. A destination on this bank releases the wait.
            let useful = !connected
                && [(span.from, span.to), (span.to, span.from)]
                    .into_iter()
                    .any(|(bank, far)| {
                        self.land_reachable(general.player, bucket, from, bank) == Ok(true)
                            && (self.land_reachable(general.player, bucket, far, to) == Ok(true)
                                || apart(far, to) < apart(bank, to))
                    });
            (told == Some(Crossing::Laying) || useful).then_some((id, [span.from, span.to]))
        });
        if let Some((site, _)) = begun {
            if self.somebody_builds(&engineers, site) {
                return self.wait_for_bridge(general.id, site);
            }
        } else if told == Some(Crossing::Laying) {
            return self.resume_march(general.id, goal);
        }
        if self.tick.0 < army.crossing_after {
            return told.is_some();
        }
        // One at work on something else keeps his job: his owner gave it.
        let free: Vec<EntityId> = engineers
            .iter()
            .copied()
            .filter(|id| !self.economy.builders.contains_key(id))
            .collect();
        if let Some((site, ends)) = begun
            && !free.is_empty()
        {
            if ends
                .iter()
                .any(|&end| self.bank_guarded(general.player, end))
            {
                if connected {
                    return self.walk_around(general.id, goal);
                }
                return self.wait_at_bank(general.id, Crossing::Enemies);
            }
            work.orders += 1;
            if self.issue_construct(general.player, &free, site).is_ok() {
                changed.extend(&free);
                return self.wait_for_bridge(general.id, site);
            }
        }
        // A winding river can have a land route around its end. Only a
        // previously surveyed shortcut justifies building on connected land.
        let shortcut = if connected {
            if !staged || free.is_empty() || !self.water_ahead(general.player, from, to) {
                return (staged || told.is_some()) && self.walk_around(general.id, goal);
            }
            let Some(span) = self.shortcut_span(general.player, from, to) else {
                return self.walk_around(general.id, goal);
            };
            Some(span)
        } else {
            None
        };
        let site = shortcut.map_or_else(
            || self.crossing_site(general.player, bucket, from, to),
            |(bank, far)| Site::At(bank, far),
        );
        let (bank, far) = match site {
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
        if free.is_empty() {
            self.tell_crossing(general.id, Some(Crossing::NoEngineer));
            return false;
        }
        if self.bank_guarded(general.player, bank) || self.bank_guarded(general.player, far) {
            if connected {
                return self.walk_around(general.id, goal);
            }
            return self.wait_at_bank(general.id, Crossing::Enemies);
        }
        work.orders += 1;
        match self.issue_build_bridge(general.player, &free, bank, far, false) {
            Ok(site) => {
                self.economy.generals.bridges += 1;
                changed.extend(&free);
                self.wait_for_bridge(general.id, site)
            }
            Err(_) if connected => self.walk_around(general.id, goal),
            Err(EconomyError::InsufficientResources) => {
                self.wait_at_bank(general.id, Crossing::NoMaterials)
            }
            Err(_) => {
                self.tell_crossing(general.id, Some(Crossing::NoPlace));
                false
            }
        }
    }

    fn somebody_builds(&self, engineers: &[EntityId], site: EntityId) -> bool {
        self.building(site).is_some_and(|b| !b.is_complete())
            && engineers.iter().any(|id| {
                let task = self.economy.builders.get(id);
                task.is_some_and(|task| task.building == site)
            })
    }

    /// The army waits for this bridge and for no other.
    fn wait_for_bridge(&mut self, general: EntityId, site: EntityId) -> bool {
        if let Some(army) = self.economy.generals.armies.get_mut(&general) {
            army.bridge = Some(site);
        }
        self.tell_crossing(general, Some(Crossing::Laying))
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

    /// Commit this leg to the existing road so the next tick cannot
    /// divert the army back to the same optional construction site.
    fn walk_around(&mut self, general: EntityId, goal: WorldPosition) -> bool {
        if !self.resume_march(general, goal) {
            return false;
        }
        if let Some(army) = self.economy.generals.armies.get_mut(&general) {
            army.routed = Some(goal);
        }
        true
    }

    fn resume_march(&mut self, general: EntityId, goal: WorldPosition) -> bool {
        let Some(army) = self.economy.generals.armies.get_mut(&general) else {
            return false;
        };
        let attack_move = army.owner_march.unwrap_or(false);
        // The same goal is a new order: the ground behind it has changed.
        army.bridge = None;
        army.destination = None;
        self.start_owner_general_move(general, goal, attack_move)
            .is_ok()
    }

    /// The shortest good place near the bank: one that opens the way to the
    /// goal before one that only leads closer, over the next river.
    fn crossing_site(
        &mut self,
        player: PlayerId,
        bucket: aoe_map::LandBucket,
        from: TileCoord,
        goal: TileCoord,
    ) -> Site {
        if let Some((bank, far)) = self.first_span(player, from, goal) {
            return Site::At(bank, far);
        }
        let front = self
            .land_frontier(player, bucket, from, goal)
            .ok()
            .flatten()
            .unwrap_or(from);
        let mut spans = Vec::new();
        let mut water = false;
        let finish = self.economy.generals.survey_work + PASS_WORK;
        // Reserve the last quarter for checking the most promising sites.
        let limit = finish - PASS_WORK / 4;
        let mut banks = Vec::new();
        for y in front.y - SEARCH_TILES..=front.y + SEARCH_TILES {
            for x in front.x - SEARCH_TILES..=front.x + SEARCH_TILES {
                banks.push(TileCoord::new(x, y));
            }
        }
        banks.sort_unstable_by_key(|&bank| (apart(bank, front), bank));
        for bank in banks {
            if self.economy.generals.survey_work >= limit {
                break;
            }
            if !self.tile_on_map(bank) || !self.tile_passable(bank) {
                continue;
            }
            let (wet, ends) = self.far_banks(bank, limit);
            water |= wet;
            for far in ends {
                if (far.x - bank.x) * (goal.x - bank.x) + (far.y - bank.y) * (goal.y - bank.y) > 0 {
                    spans.push((bank, far));
                }
            }
        }
        if spans.is_empty() {
            return if water { Site::Closed } else { Site::Dry };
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
        for (_, _, bank, far) in sites {
            if self.economy.generals.survey_work >= finish {
                break;
            }
            if self.known_bridge_site(player, bank, far) {
                return Site::At(bank, far);
            }
        }
        Site::Closed
    }

    fn known_bridge_site(&mut self, player: PlayerId, bank: TileCoord, far: TileCoord) -> bool {
        self.economy.generals.survey_work += PLACEMENT_WORK;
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

    /// An armed enemy the player sees, a soldier or a tower, stands at this
    /// end of the bridge.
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
                && self.unit_state_stats(&u).attack > 0
                && self.unit_visible_to(player, u.id)
        }) || self.enemy_buildings_near(rect, player) && self.tower_in(rect, player)
    }

    fn tower_in(&self, rect: TileRect, player: PlayerId) -> bool {
        (rect.min.y..rect.max.y)
            .flat_map(|y| (rect.min.x..rect.max.x).map(move |x| TileCoord::new(x, y)))
            .filter_map(|tile| self.building(self.building_at_tile(tile)?))
            .any(|b| {
                b.is_complete()
                    && self.is_enemy(player, b.player)
                    && self.building_attack(b.player, b.kind).is_some()
                    && self.building_entity_visible_to(player, b.id)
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

    /// A direct selection replaces a building order even if the Engineer
    /// already belongs to this General. Unselected builders keep working.
    pub(super) fn release_selected_engineers(
        &mut self,
        player: PlayerId,
        general: EntityId,
        ids: &[EntityId],
    ) {
        for &id in ids {
            if self.economy.builders.contains_key(&id)
                && self.general_controller(id) == Some(general)
                && self.unit(id).is_some_and(|u| u.kind == UnitKind::Engineer)
                && self.issue_stop(player, id).is_ok()
                && let Some(army) = self.economy.generals.armies.get_mut(&general)
            {
                army.commander_march = None;
                for squad in &mut army.squads {
                    if squad.members.contains(&id) {
                        squad.final_leg = false;
                        squad.march = None;
                    }
                }
            }
        }
    }

    /// Engineers ordered together with a General join his army for good.
    pub(super) fn engineers_follow_order(
        &mut self,
        player: PlayerId,
        general: EntityId,
        ids: &[EntityId],
    ) {
        for &id in ids {
            if let Some(unit) = self
                .unit(id)
                .filter(|u| u.kind == UnitKind::Engineer && u.player == player)
                && self.general_controller(id).is_none()
            {
                self.claim_general_unit(general, unit);
                if self.general_controller(id) == Some(general) {
                    self.economy.generals.manual.remove(&id);
                    // A repeated objective must replace any independent walk
                    // the newly selected Engineer still has in progress.
                    if let Some(army) = self.economy.generals.armies.get_mut(&general) {
                        army.commander_march = None;
                    }
                }
            }
        }
    }
}

/// Tiles between two places when diagonals count as one.
fn apart(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

//! A Ranger's turn: tidy the crew, adopt idle scouts, walk the Ranger to its place, give each
//! idle scout one move (a sweep point, a post, or unexplored ground of its own) and count the
//! enemies the crew sees. It trains what the crew lacks at a Stable nearby. Every order is one
//! the player could give: a move, auto-scout or training.
use super::{
    ADOPT_TILES, KEEP_TILES, PERIOD_SECONDS, RANGER_CREW, RangerGoal, SIGHT_TILES, SWEEP_TILES,
    WATCH_TILES, distance,
};
use crate::game_world::IdList;
use crate::{BuildingKind, GameUnit, GameWorld, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};
use std::collections::BTreeSet;

/// The eight compass directions a ring of points is laid on.
pub(super) const RING: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

struct Sighting {
    count: u8,
    nearest: Option<TileCoord>,
    muster: Option<(PlayerId, TileCoord)>,
}

fn idle(unit: &GameUnit) -> bool {
    unit.hp > 0 && unit.task == UnitTask::Idle && !unit.moving && !unit.planning
}

fn ring_point(center: TileCoord, radius: i32, index: usize) -> TileCoord {
    let (dx, dy) = RING[index % RING.len()];
    TileCoord::new(center.x + dx * radius, center.y + dy * radius)
}

impl GameWorld {
    /// The Rangers due this tick take their turns in id order.
    pub(in crate::game_world) fn advance_rangers(&mut self) {
        if self.economy.rangers.records.is_empty() {
            return;
        }
        let period = u64::from(self.config.tick_hz) * PERIOD_SECONDS;
        let now = self.tick.0;
        let due: Vec<EntityId> = self
            .economy
            .rangers
            .records
            .keys()
            .copied()
            .filter(|id| (now + u64::from(id.0)).is_multiple_of(period))
            .collect();
        for id in due {
            self.ranger_turn(id);
        }
    }

    pub(in crate::game_world) fn ranger_turn(&mut self, id: EntityId) {
        let Some(unit) = self.unit(id).filter(|u| u.hp > 0 && !self.embarked(id)) else {
            return;
        };
        let Some(record) = self.economy.rangers.records.get(&id) else {
            return;
        };
        let (player, goal, crew) = (record.player, record.goal, record.crew.clone());
        let here = unit.position.tile_floor();
        let mut work = 1u64;
        let mut crew = self.tidy_scouts(id, player, crew);
        work += crew.len() as u64;
        let room = RANGER_CREW.saturating_sub(crew.len());
        // A loaded game has the scouts still exploring but not whose they were.
        let restored = self.economy.rangers.restored.remove(&id);
        let fresh = self.adoptable_scouts(player, here, room, restored, restored);
        work += fresh.len() as u64;
        for &scout in &fresh {
            crew.insert(scout);
            self.economy.rangers.crewed.insert(scout, id);
        }
        if fresh.len() < room {
            self.train_scout(player, here);
        }
        // With the whole map in view there is nothing to explore: the crew stays by it.
        let explore = goal.is_none() && !self.fog_disabled();
        let mut explorers: Vec<EntityId> = Vec::new();
        let mut recalled: Vec<EntityId> = Vec::new();
        let place = goal.map(RangerGoal::place);
        let mut acts: Vec<(EntityId, TileCoord)> = Vec::new();
        if let Some(place) = place {
            let heading = self
                .movement_order(id)
                .map(|order| order.destination.tile_floor());
            let wandering = heading.is_some_and(|at| distance(at, place) > 2 * KEEP_TILES);
            if distance(here, place) > KEEP_TILES && (idle(&unit) || wandering) {
                acts.push((id, place));
            }
        }
        let leg = self.tick.0 / (u64::from(self.config.tick_hz) * PERIOD_SECONDS);
        for (index, &scout) in crew.iter().enumerate() {
            let Some(s) = self.unit(scout) else {
                continue;
            };
            // An order replaces its own exploring. The move goes out in the same
            // turn, so the scout is never seen as one the player sent away.
            let recall = s.auto_scout && !explore;
            if recall {
                recalled.push(scout);
            } else if s.auto_scout || !idle(&s) {
                continue;
            }
            if explore {
                explorers.push(scout);
                continue;
            }
            let at = s.position.tile_floor();
            let wanted = match goal {
                Some(RangerGoal::Sweep(center)) => {
                    let step = usize::try_from(leg % 8).unwrap_or(0) + index;
                    Some(ring_point(center, SWEEP_TILES, step))
                }
                Some(RangerGoal::Watch(center)) => {
                    let post = ring_point(center, WATCH_TILES, index);
                    (recall || distance(at, post) > 1).then_some(post)
                }
                None => (recall || distance(at, here) > KEEP_TILES).then_some(here),
            };
            let Some(wanted) = wanted else { continue };
            work += 1;
            if self.scout_route(player, UnitKind::Scout, at, wanted) {
                acts.push((scout, wanted));
            }
        }
        let Sighting {
            count: sighted,
            nearest,
            muster,
        } = self.sightings(player, here, &crew, id);
        self.send_spies(id, player, here, muster);
        work += u64::from(sighted);
        self.economy.rangers.work += work;
        for scout in explorers {
            self.economy.scouts.insert(scout, Default::default());
            self.units[self.lookup[&scout]].state.auto_scout = true;
            // An explorer picks no fights: a target search asleep on it is over.
            self.combat.quiet.wake(scout);
        }
        for scout in recalled {
            self.cancel_auto_scout(scout);
        }
        for (unit, tile) in acts {
            if let Ok(at) = WorldPosition::from_tile_center(tile) {
                let _ = self.issue_task_move(unit, at);
            }
        }
        let Some(record) = self.economy.rangers.records.get(&id) else {
            return;
        };
        let last = nearest.or(record.last_sighting);
        let changed =
            record.crew != crew || record.sighted != sighted || record.last_sighting != last;
        if changed && let Some(record) = self.economy.rangers.records.get_mut(&id) {
            record.crew = crew;
            record.sighted = sighted;
            record.last_sighting = last;
        }
    }

    /// Every scout-line unit: the Scout and what research makes of it, and the
    /// scout a civilisation starts with.
    pub(in crate::game_world::economy) fn is_ranger_scout(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> bool {
        matches!(
            kind,
            UnitKind::Scout | UnitKind::LightCavalry | UnitKind::Hussar
        ) || self
            .civilisation_rules(player)
            .is_some_and(|rules| rules.starting_scout() == kind)
    }

    /// One scout at a time, paid like any other, at a free Stable in reach whose
    /// new units stay in reach: a rally point far off would take it away.
    fn train_scout(&mut self, player: PlayerId, here: TileCoord) {
        let scout = self
            .civilisation_rules(player)
            .map_or(UnitKind::Scout, |rules| rules.starting_scout());
        let near = |at: TileCoord| distance(at, here) <= ADOPT_TILES;
        let mut free = Vec::new();
        let personal = self.vision.human_seats.contains(&player);
        for b in self.player_buildings_of(player, BuildingKind::Stable) {
            if !b.is_complete() || !near(b.footprint.min) {
                continue;
            }
            // Even a nearby flag reserves these scouts for their owner.
            // Neither buy one nor count it towards the crew.
            if personal && b.rally_point.is_some() {
                continue;
            }
            // A scout already on the way fills the next place.
            if b.production_queue.iter().any(|entry| {
                entry
                    .kind
                    .unit()
                    .is_some_and(|kind| self.is_ranger_scout(player, kind))
            }) {
                return;
            }
            let stays = b
                .rally_point
                .is_none_or(|rally| near(rally.position.tile_floor()));
            if b.production_queue.is_empty() && stays {
                free.push(b.id);
            }
        }
        // One just trained and still walking to its rally point is on the way too.
        if !free.is_empty()
            && self
                .adoptable_scouts(player, here, 1, true, false)
                .is_empty()
        {
            for stable in free {
                if self.issue_train(player, stable, scout).is_ok() {
                    break;
                }
            }
        }
    }

    /// The crew without the dead, the departed and the scouts the player took away.
    fn tidy_scouts(&mut self, ranger: EntityId, player: PlayerId, crew: IdList) -> IdList {
        let mut kept = IdList::new();
        for scout in crew {
            let stays = self.unit(scout).is_some_and(|u| {
                u.hp > 0
                    && self.is_ranger_scout(player, u.kind)
                    && u.player == player
                    && !self.commanded(scout)
            }) && self.ranger_of(scout) == Some(ranger);
            if stays {
                kept.insert(scout);
            } else if self.ranger_of(scout) == Some(ranger) {
                self.economy.rangers.crewed.remove(&scout);
            }
        }
        kept
    }

    /// A Captain or a Vassal leads it.
    fn commanded(&self, scout: EntityId) -> bool {
        self.awaiting_captain(scout)
            || self.captain_of(scout).is_some()
            || self.vassal_controller(scout).is_some()
    }

    /// The nearest scouts of the player that no one leads yet: idle ones, or
    /// with `busy` also those walking or exploring; with `explorers` also those
    /// exploring anywhere on the map.
    fn adoptable_scouts(
        &self,
        player: PlayerId,
        here: TileCoord,
        room: usize,
        busy: bool,
        explorers: bool,
    ) -> Vec<EntityId> {
        if room == 0 {
            return Vec::new();
        }
        let reach = if explorers {
            self.config.width_tiles.max(self.config.height_tiles)
        } else {
            ADOPT_TILES
        };
        let rect =
            TileRect::from_xywh(here.x - reach, here.y - reach, 2 * reach + 1, 2 * reach + 1)
                .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut found = Vec::new();
        self.visit_units_in_rect(rect, |u| {
            if self.is_ranger_scout(player, u.kind)
                && u.player == player
                && u.hp > 0
                && !self.is_deserter(u.id)
                && ((distance(u.position.tile_floor(), here) <= ADOPT_TILES
                    && (busy || (idle(u) && !u.auto_scout)))
                    || (explorers && u.auto_scout))
                && !self.commanded(u.id)
                && !self.economy.rangers.crewed.contains_key(&u.id)
                && !self.economy.rangers.released.contains(&u.id)
                && !self.on_personal_guard(u.player, u.id)
            {
                found.push((distance(u.position.tile_floor(), here), u.id));
            }
        });
        found.sort_unstable();
        found.into_iter().take(room).map(|(_, id)| id).collect()
    }

    /// The enemy units the Ranger and its crew see now, and the one nearest the Ranger.
    fn sightings(
        &self,
        player: PlayerId,
        here: TileCoord,
        crew: &IdList,
        ranger: EntityId,
    ) -> Sighting {
        let mut muster = None;
        let mut seen = BTreeSet::new();
        let mut nearest: Option<(i32, EntityId, TileCoord)> = None;
        let agents = self
            .economy
            .rangers
            .records
            .get(&ranger)
            .into_iter()
            .flat_map(|r| r.patrol.agents.iter().flatten().map(|agent| agent.id));
        for member in crew.iter().copied().chain([ranger]).chain(agents) {
            let Some(unit) = self.unit(member) else {
                continue;
            };
            let at = unit.position.tile_floor();
            let spy = unit.kind == UnitKind::Spy;
            let reach = if spy {
                let Some((_, _, los)) = self.unit_observer(&unit) else {
                    continue;
                };
                i32::from(los)
            } else {
                SIGHT_TILES
            };
            let rect =
                TileRect::from_xywh(at.x - reach, at.y - reach, 2 * reach + 1, 2 * reach + 1)
                    .clamp(self.config.width_tiles, self.config.height_tiles);
            let mut troops = std::collections::BTreeMap::new();
            self.visit_units_in_rect(rect, |u| {
                let tile = u.position.tile_floor();
                if u.hp > 0
                    && !self.is_deserter(u.id)
                    && self.is_enemy(player, u.player)
                    && (!spy || (tile.x - at.x).pow(2) + (tile.y - at.y).pow(2) <= reach * reach)
                    && self.unit_visible_to(player, u.id)
                    && seen.insert(u.id)
                {
                    if !spy && self.soldier_role(u.player, u.kind).is_some() {
                        let group = troops.entry(u.player).or_insert((0u32, tile));
                        group.0 += 1 + self.ranks.count(u.id);
                        group.1 = group.1.min(tile);
                    }
                    let key = (distance(tile, here), u.id, tile);
                    nearest = Some(nearest.map_or(key, |best| best.min(key)));
                }
            });
            for (realm, (count, tile)) in troops {
                if count >= super::watch::MUSTER && self.watch_realm(player, realm) {
                    let key = (count, realm, tile);
                    muster = Some(muster.map_or(key, |best| key.max(best)));
                }
            }
        }
        Sighting {
            count: u8::try_from(seen.len()).unwrap_or(u8::MAX),
            nearest: nearest.map(|(_, _, tile)| tile),
            muster: muster.map(|(_, realm, tile)| (realm, tile)),
        }
    }

    pub(super) fn scout_route(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        if !(0..width).contains(&to.x) || !(0..height).contains(&to.y) {
            return false;
        }
        !self.has_route_navigation()
            || aoe_map::LandBucket::for_radius(kind.collision_radius()).is_none_or(|bucket| {
                self.land_reachable(player, bucket, from, to)
                    .unwrap_or(false)
            })
    }
}

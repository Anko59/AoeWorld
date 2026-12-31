//! Lookouts use remembered buildings and the crew's own sightings. No
//! inspection of enemy orders, invisible units or unseen capital changes.
use super::{
    decide::RING,
    distance,
    patrol::{Agent, Patrol, Post},
};
use crate::{BuildingKind, GameBuilding, GameWorld, UnitKind};
use aoe_core::{AlertKind, AlertRole, EntityId, PlayerId, TileCoord, TileRect, WorldPosition};

/// Three soldiers moving together count as a departing army. After the
/// rearguard disappears, allow half a minute for stragglers.
pub(super) const MUSTER: u32 = 3;
const QUIET: u64 = 30;

#[derive(Clone, Copy)]
struct Objective {
    realm: PlayerId,
    focus: TileCoord,
    site: Option<EntityId>,
    radius: i32,
    priority: u8,
}

fn danger(b: &GameBuilding) -> TileRect {
    let r = i32::from(b.kind.rules().los);
    let f = b.footprint;
    TileRect::from_xywh(
        f.min.x - r,
        f.min.y - r,
        f.width() + 2 * r,
        f.height() + 2 * r,
    )
}

impl GameWorld {
    pub(super) fn watch_realm(&self, player: PlayerId, other: PlayerId) -> bool {
        !self.defeated(other)
            && self.is_enemy(player, other)
            && (self.at_war(player, other) || self.nearest_town_players(player).contains(&other))
    }

    /// The town neighbours already used by research supply the frontier.
    /// The oldest known Town Center is the likely capital under fog.
    pub(super) fn assign_posts(
        &self,
        player: PlayerId,
        home: TileCoord,
        patrol: &mut Patrol,
        muster: Option<(PlayerId, TileCoord)>,
    ) {
        let mut goals = Vec::new();
        if let Some((realm, focus)) = muster
            && self.watch_realm(player, realm)
        {
            goals.push(Objective {
                realm,
                focus,
                site: None,
                radius: 4,
                priority: 0,
            });
        }
        let mut towns = std::collections::BTreeSet::new();
        self.known_defences(player, |b| {
            if !b.is_complete() || !self.watch_realm(player, b.player) {
                return;
            }
            let town = b.kind == BuildingKind::TownCenter;
            let capital = self.building_entity_visible_to(player, b.id)
                && self
                    .king(b.player)
                    .is_some_and(|(_, seat)| seat == Some(b.id));
            let priority = if capital {
                towns.insert(b.player);
                1
            } else if town {
                if towns.insert(b.player) { 2 } else { 4 }
            } else if b.kind == BuildingKind::Castle {
                3
            } else {
                return;
            };
            let f = b.footprint;
            let focus = TileCoord::new(f.min.x + f.width() / 2, f.min.y + f.height() / 2);
            let radius = if town {
                i32::from(b.kind.rules().los) + f.width() / 2 + 2
            } else {
                6
            };
            goals.push(Objective {
                realm: b.player,
                focus,
                site: Some(b.id),
                radius,
                priority,
            });
        });
        goals.sort_by_key(|g| {
            (
                !self.at_war(player, g.realm),
                g.priority,
                distance(home, g.focus),
                g.site,
            )
        });
        let mut first: Option<Post> = None;
        for spy in patrol.agents.iter_mut().flatten() {
            let Some(unit) = self.unit(spy.id) else {
                continue;
            };
            let from = unit.position.tile_floor();
            let next = goals
                .iter()
                .filter(|g| first.is_none_or(|post| g.focus != post.focus))
                .chain(&goals)
                .find_map(|goal| self.spy_lookout(player, from, *goal, first.map(|p| p.lookout)));
            if spy.post != next {
                spy.soldiers = 0;
                spy.post = next;
            }
            first = next;
        }
    }

    fn known_defences(&self, player: PlayerId, mut visit: impl FnMut(&GameBuilding)) {
        if self.fog_disabled() {
            for (&(owner, kind), ids) in &self.economy.dropoffs {
                if kind.is_domain_seat() && self.watch_realm(player, owner) {
                    for id in ids {
                        if let Some(b) = self.economy.buildings.get(id) {
                            visit(b);
                        }
                    }
                }
            }
        } else {
            for b in self.remembered_land_buildings(player) {
                if b.kind.is_domain_seat() {
                    visit(b);
                }
            }
        }
    }

    fn spy_lookout(
        &self,
        player: PlayerId,
        from: TileCoord,
        goal: Objective,
        occupied: Option<TileCoord>,
    ) -> Option<Post> {
        let at = goal.focus;
        let mut points =
            RING.map(|(dx, dy)| TileCoord::new(at.x + goal.radius * dx, at.y + goal.radius * dy));
        points.sort_by_key(|&p| {
            let dx = i64::from(p.x - from.x);
            let dy = i64::from(p.y - from.y);
            dx * dx + dy * dy
        });
        let lookout = points.into_iter().find(|&p| {
            Some(p) != occupied && self.spy_step_ok(player, from, p) && !self.spy_danger(player, p)
        })?;
        Some(Post {
            realm: goal.realm,
            focus: at,
            lookout,
            site: goal.site,
        })
    }

    fn spy_step_ok(&self, player: PlayerId, from: TileCoord, to: TileCoord) -> bool {
        self.scout_route(player, UnitKind::Spy, from, to)
            && !self.economy.blocked_tiles.contains(&to)
            && self
                .unit_tile_passable(UnitKind::Spy, to, &|| false)
                .unwrap_or(false)
    }

    fn spy_danger(&self, player: PlayerId, at: TileCoord) -> bool {
        self.spy_hazards(player, at, 14)
            .iter()
            .any(|area| area.contains(at))
    }

    /// The same local building index and footprint distance as exposure.
    fn spy_hazards(&self, player: PlayerId, at: TileCoord, r: i32) -> Vec<TileRect> {
        let area = TileRect::from_xywh(at.x - r, at.y - r, 2 * r + 1, 2 * r + 1)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut zones = Vec::new();
        if self.enemy_buildings_near(area, player) {
            let mut seen = std::collections::BTreeSet::new();
            for y in area.min.y..area.max.y {
                for x in area.min.x..area.max.x {
                    if let Some(id) = self.building_at_tile(TileCoord::new(x, y))
                        && seen.insert(id)
                        && let Some(b) = self.economy.buildings.get(&id)
                        && b.hp > 0
                        && !b.is_unstarted()
                        && self.is_enemy(player, b.player)
                        && (b.kind.is_tower() || b.kind == BuildingKind::TownCenter)
                    {
                        zones.push(danger(b));
                    }
                }
            }
        }
        zones
    }

    /// Look ahead a further eight tiles on every turn. Take a visible
    /// corner around the first detection square crossing the route.
    fn safe_leg(&self, player: PlayerId, from: TileCoord, to: TileCoord) -> Option<TileCoord> {
        let hazards = self.spy_hazards(player, from, 22);
        if hazards.is_empty() {
            return Some(to);
        }
        let crossing = |end: TileCoord, steps: i32| {
            let n = distance(from, end).max(1);
            (1..=steps.min(n)).find_map(|i| {
                let step =
                    |a: i32, b: i32| a + (i64::from(b - a) * i64::from(i) / i64::from(n)) as i32;
                let p = TileCoord::new(step(from.x, end.x), step(from.y, end.y));
                hazards.iter().find(|zone| zone.contains(p))
            })
        };
        let Some(zone) = crossing(to, 8) else {
            return Some(to);
        };
        let mut corners = Vec::new();
        for x in [zone.min.x - 2, zone.max.x + 1] {
            for y in [zone.min.y - 2, zone.max.y + 1] {
                let p = TileCoord::new(x, y);
                if distance(from, p) > 1
                    && !hazards.iter().any(|z| z.contains(p))
                    && (zone.contains(from) || crossing(p, distance(from, p)).is_none())
                    && self.spy_step_ok(player, from, p)
                {
                    corners.push((distance(from, p) + distance(p, to), distance(p, to), p));
                }
            }
        }
        corners.into_iter().min().map(|(_, _, p)| p)
    }

    pub(super) fn spy_watch(
        &mut self,
        player: PlayerId,
        ranger: EntityId,
        home: TileCoord,
        spy: &mut Agent,
    ) {
        let Some(unit) = self.unit(spy.id) else {
            return;
        };
        let Some((_, from, sight)) = self.unit_observer(&unit) else {
            return;
        };
        let Some(post) = spy.post else {
            if unit.moving || unit.planning {
                let _ = self.issue_stop(player, spy.id);
            }
            return;
        };
        let reach = i32::from(sight);
        let area =
            TileRect::from_xywh(from.x - reach, from.y - reach, 2 * reach + 1, 2 * reach + 1);
        let mut seen = 0u32;
        let mut coming = 0u32;
        self.visit_units_in_rect(area, |u| {
            if u.player != post.realm
                || u.hp == 0
                || self.is_deserter(u.id)
                || !self.unit_visible_to(player, u.id)
                || self.soldier_role(u.player, u.kind).is_none()
            {
                return;
            }
            let tile = u.position.tile_floor();
            if (tile.x - from.x).pow(2) + (tile.y - from.y).pow(2) > reach * reach {
                return;
            }
            let count = 1 + self.ranks.count(u.id);
            seen += count;
            let dx = i64::from(u.position.x - u.previous_position.x);
            let dy = i64::from(u.position.y - u.previous_position.y);
            if u.moving && dx * i64::from(home.x - tile.x) + dy * i64::from(home.y - tile.y) > 0 {
                coming += count;
            }
        });
        spy.soldiers = seen;
        if coming >= MUSTER {
            let now = self.tick.0;
            let last = self
                .economy
                .spies
                .intel
                .departures
                .insert((player, post.realm), now);
            if last.is_none_or(|t| now.saturating_sub(t) >= QUIET * u64::from(self.config.tick_hz))
            {
                self.raise_alert(
                    player,
                    AlertKind::ArmyApproaching,
                    Some(ranger),
                    Some(AlertRole::Ranger),
                    (from, None),
                    format!(
                        "Ranger reports {coming} soldiers of Realm {} marching towards our land.",
                        u32::from(post.realm.0) + 1
                    ),
                );
            }
        }
        if distance(from, post.lookout) <= 1 {
            self.economy.rangers.spy_posts += 1;
            return;
        }
        let goal = self.safe_leg(player, from, post.lookout);
        if let Some(goal) = goal {
            if self
                .movement_order(spy.id)
                .is_none_or(|o| o.destination.tile_floor() != goal)
                && !unit.planning
                && let Ok(at) = WorldPosition::from_tile_center(goal)
            {
                let _ = self.issue_task_move(spy.id, at);
            }
        } else if unit.moving || unit.planning {
            let _ = self.issue_stop(player, spy.id);
        }
    }
}

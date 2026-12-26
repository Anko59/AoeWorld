//! Steward land ownership follows walking costs. Water work keeps its own
//! shoreline service area so a land barrier does not strand fishing boats.
use super::{Home, STEWARD_RULES};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, TileRect, WorldPosition};
use std::sync::Arc;

fn d2(a: WorldPosition, b: WorldPosition) -> i64 {
    let dx = i64::from(a.x) - i64::from(b.x);
    let dy = i64::from(a.y) - i64::from(b.y);
    dx * dx + dy * dy
}
/// One domain's walking-zone ownership answers by tile. The zone marks every
/// domain whose ownership can move as changed, which restarts its sweeps and
/// replaces this memo; until then each tile's answer stays the same. Job
/// searches, the controller check and the building copy ask again every visit.
#[derive(Debug, Default)]
pub(super) struct Owned(
    std::sync::Mutex<
        std::collections::HashMap<
            TileCoord,
            bool,
            std::hash::BuildHasherDefault<crate::game_world::visibility::TileHasher>,
        >,
    >,
);

impl Owned {
    fn get(&self, tile: TileCoord) -> Option<bool> {
        let memo = self.0.lock().unwrap_or_else(|e| e.into_inner());
        memo.get(&tile).copied()
    }

    fn insert(&self, tile: TileCoord, owns: bool) {
        let mut memo = self.0.lock().unwrap_or_else(|e| e.into_inner());
        memo.insert(tile, owns);
    }
}

impl Home {
    pub(super) fn connects_contact(&self, from: TileCoord, contact: TileCoord) -> bool {
        self.regions.as_ref().is_none_or(|regions| {
            let start = regions.label_near(from);
            start == 0 || regions.label(contact) == start
        })
    }

    /// Inside the circle and not closer to (or tied but lower-ID than) another
    /// active town_center of the same player.
    pub(crate) fn owns(&self, at: WorldPosition) -> bool {
        self.walking.as_ref().map_or_else(
            || self.owns_water(at),
            |walking| {
                let tile = at.tile_floor();
                // Region labels are built from the same clipped ownership
                // raster. An owned resource or blocked tile may have no
                // walking label, so only a positive label settles the query.
                if self.regions.as_ref().is_some_and(|r| r.label(tile) != 0) {
                    #[cfg(test)]
                    assert!(walking.owns(self.id, tile), "stale region at {tile:?}");
                    return true;
                }
                if let Some(owns) = self.owned.get(tile) {
                    #[cfg(test)]
                    assert_eq!(
                        owns,
                        walking.owns(self.id, tile),
                        "stale ownership at {tile:?}"
                    );
                    return owns;
                }
                let owns = walking.owns(self.id, tile);
                self.owned.insert(tile, owns);
                owns
            },
        )
    }

    pub(crate) fn owns_water(&self, at: WorldPosition) -> bool {
        self.contains(at) && {
            let mine = d2(self.center, at);
            !self.rivals.iter().any(|&(id, c)| {
                let theirs = d2(c, at);
                theirs < mine || (theirs == mine && id < self.id)
            })
        }
    }

    pub(super) fn owns_resident(&self, kind: UnitKind, at: WorldPosition) -> bool {
        if kind == UnitKind::FishingShip {
            self.owns_water(at)
        } else {
            self.owns(at)
        }
    }

    /// Every margin-expanded corner fits the service area, and the site's
    /// centre belongs to this office. Docks can be centred over water.
    pub(in super::super) fn covers(&self, rect: TileRect, margin: i32) -> bool {
        self.covers_site(rect, margin, false)
    }

    pub(super) fn covers_shore(&self, rect: TileRect, margin: i32) -> bool {
        self.covers_site(rect, margin, true)
    }

    fn covers_site(&self, rect: TileRect, margin: i32, shore: bool) -> bool {
        let center = WorldPosition::new(
            (rect.min.x + rect.max.x) * FIXED_SUBUNITS_PER_TILE / 2,
            (rect.min.y + rect.max.y) * FIXED_SUBUNITS_PER_TILE / 2,
        );
        // The corners first: a distance test rejects the far buildings of a
        // sweep before the dearer ownership lookup in the walking zone.
        [rect.min.x - margin, rect.max.x + margin]
            .into_iter()
            .all(|x| {
                [rect.min.y - margin, rect.max.y + margin]
                    .into_iter()
                    .all(|y| {
                        self.contains(WorldPosition::new(
                            x * FIXED_SUBUNITS_PER_TILE,
                            y * FIXED_SUBUNITS_PER_TILE,
                        ))
                    })
            })
            && if shore {
                self.owns_water(center)
            } else {
                self.owns(center)
            }
    }
}
impl GameWorld {
    /// A player publishes all its walking fields together. Unseating a
    /// town clears them all. For boats and players using circles the
    /// nearest active centre wins, with ties by id. Any closer rival of a
    /// town in reach must also be in reach and their circles must overlap.
    pub(super) fn steward_residence(&self, unit: &crate::GameUnit) -> Option<EntityId> {
        let player = unit.player;
        let domains = self.economy.stewards.by_player.get(&player)?;
        let (&first, _) = domains.first_key_value()?;
        let homes = &self.economy.steward_homes;
        let home = homes.get(&first)?;
        let owner = if domains.len() == 1 {
            home.owns_resident(unit.kind, unit.position)
                .then_some(first)
        } else if unit.kind != UnitKind::FishingShip && home.walking.is_some() {
            self.economy
                .walking
                .stewards
                .owner(player, unit.position.tile_floor())
        } else {
            domains
                .iter()
                .map(|(&id, &center)| (d2(center, unit.position), id))
                .min()
                .map(|(_, id)| id)
                .filter(|id| homes[id].contains(unit.position))
        };
        #[cfg(test)]
        {
            let expected = domains
                .keys()
                .copied()
                .find(|id| homes[id].owns_resident(unit.kind, unit.position));
            assert_eq!(owner, expected, "wrong steward after a tile change");
        }
        owner
    }

    pub(super) fn refresh_steward_walk(&mut self) {
        let period = self.config.tick_hz;
        let seats = &self.vision.human_seats;
        // No seats (tests, benches, all-AI hosts): everyone is watched.
        let watched = |player| seats.is_empty() || seats.contains(&player);
        let stagger = self.economy.walking.staggering(self.tick.0);
        let due = self
            .economy
            .walking
            .stewards
            .due(self.tick.0, period, stagger, watched);
        // A village that already owns a walking field keeps it live,
        // including after changes to the set of connected players.
        // A distant AI realm can start directly with centre-based claims.
        let due: Vec<_> = due
            .into_iter()
            .filter(|key| {
                watched(key.1) || !self.economy.walking.stewards.awaiting_first_look(key.1)
            })
            .collect();
        self.open_steward_zones(due);
    }

    /// The zones of the people who play, built while the world loads: one
    /// flood of a large realm would hold up a tick of the match.
    pub(in crate::game_world) fn open_own_zones(&mut self) {
        let seats = &self.vision.human_seats;
        let own = |player| seats.contains(&player);
        let stewards = self.economy.walking.stewards.unopened(own);
        let vassals = self.economy.walking.vassals.unopened(own);
        self.open_steward_zones(stewards);
        self.open_vassal_zones(vassals);
    }

    fn open_steward_zones(&mut self, due: Vec<(u32, PlayerId)>) {
        // Each zone is a flood that only reads the world: the due ones are
        // built side by side, then published in key order.
        let cache = &self.economy.walking;
        let built = crate::game_world::office::worker::map_due(&due, |&key| {
            cache.stewards.refresh(self, key, false)
        });
        for (key, walking) in due.into_iter().zip(built) {
            let Some(walking) = walking else {
                continue;
            };
            for id in walking.offices() {
                if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                    if home.walking.is_none() || walking.zone_changed(id) {
                        home.walk_recheck = true;
                        home.regions = None;
                        // The zone moved: sweep the buildings and units it
                        // now covers, from the start.
                        home.restart_sweeps();
                        self.economy
                            .stewards
                            .controlled
                            .mark(home.workers.iter().copied());
                    }
                    home.walking = Some(walking.clone());
                }
            }
            self.economy.walking.stewards.publish(key, walking, true);
        }
    }

    pub(super) fn recheck_steward_walk(&mut self, id: EntityId, changed: &mut Vec<EntityId>) {
        let Some(home) = self.economy.steward_homes.get_mut(&id) else {
            return;
        };
        if !std::mem::take(&mut home.walk_recheck) {
            return;
        }
        let player = home.player;
        let workers = home
            .workers
            .iter()
            .copied()
            .filter(|worker| {
                self.economy.gatherers.get(worker).is_some_and(|job| {
                    job.farm.is_none()
                        && home
                            .walking
                            .as_ref()
                            .and_then(|zone| zone.patch_owner(job.tile))
                            .is_some_and(|owner| owner != id)
                })
            })
            .collect::<Vec<_>>();
        for worker in workers {
            self.record_order_decisions(1);
            if self.issue_stop(player, worker).is_ok() {
                changed.push(worker);
            }
        }
    }

    /// Recompute each active domain's nearby rivals for one player. Runs only
    /// when a domain activates or deactivates, never per tick.
    pub(super) fn refresh_steward_territory(&mut self, player: PlayerId) {
        let members: Vec<(EntityId, WorldPosition)> = self
            .economy
            .stewards
            .by_player
            .get(&player)
            .map(|m| m.iter().map(|(id, at)| (*id, *at)).collect())
            .unwrap_or_default();
        let reach = i64::from(2 * STEWARD_RULES.radius_tiles * FIXED_SUBUNITS_PER_TILE);
        for &(id, center) in &members {
            let rivals = members
                .iter()
                .filter(|&&(other, at)| other != id && d2(center, at) <= reach * reach)
                .copied()
                .collect();
            if let Some(home) = self.economy.steward_homes.get_mut(&id) {
                self.economy
                    .stewards
                    .controlled
                    .mark(home.workers.iter().chain(&home.navy.ships).copied());
                home.rivals = rivals;
            }
        }
    }
}

// Connectivity is clipped to the office's territory using the same region
// steps as its walking field. Passing through another office is disallowed.
#[derive(Debug)]
pub(super) struct Regions {
    bounds: TileRect,
    // Zero means closed or outside the walking zone.
    labels: Vec<u32>,
}

impl Regions {
    fn label(&self, tile: TileCoord) -> u32 {
        if !self.bounds.contains(tile) {
            return 0;
        }
        let (x, y) = (tile.x - self.bounds.min.x, tile.y - self.bounds.min.y);
        self.labels[(y * self.bounds.width() + x) as usize]
    }

    fn label_near(&self, tile: TileCoord) -> u32 {
        for r in 0..=1 {
            for dy in -r..=r {
                for dx in -r..=r {
                    let label = self.label(TileCoord::new(tile.x + dx, tile.y + dy));
                    if label != 0 {
                        return label;
                    }
                }
            }
        }
        0
    }

    /// Can a walker at `from` reach the tiles touching `target` without
    /// leaving the territory? Unknown starting ground is allowed.
    pub(super) fn connects(&self, from: TileCoord, target: TileRect) -> bool {
        let start = self.label_near(from);
        if start == 0 {
            return true;
        }
        (target.min.y - 1..=target.max.y).any(|y| {
            (target.min.x - 1..=target.max.x).any(|x| self.label(TileCoord::new(x, y)) == start)
        })
    }

    /// Does this territory hold ground beside `target` that a walker at
    /// `from` cannot reach? Ground beyond the territory says nothing.
    fn cuts_off(&self, from: TileCoord, target: TileRect) -> bool {
        !self.connects(from, target)
            && (target.min.y - 1..=target.max.y).any(|y| {
                (target.min.x - 1..=target.max.x).any(|x| self.label(TileCoord::new(x, y)) != 0)
            })
    }
}

impl Home {
    pub(in super::super) fn connects(&self, from: TileCoord, target: TileRect) -> bool {
        self.regions
            .as_ref()
            .is_none_or(|regions| regions.connects(from, target))
    }
    pub(in super::super) fn cuts_off(&self, from: TileCoord, target: TileRect) -> bool {
        self.regions
            .as_ref()
            .is_some_and(|regions| regions.cuts_off(from, target))
    }
    pub(super) fn connects_tile(&self, from: TileCoord, target: TileCoord) -> bool {
        self.connects(
            from,
            TileRect::new(target, TileCoord::new(target.x + 1, target.y + 1)),
        )
    }
}

impl GameWorld {
    /// Labels every domain of this pass whose labels are stale, each on its
    /// own task: labels are a pure function of the domain's walking zone, and
    /// zones change only before the pass (`refresh_steward_walk`), so a visit
    /// finds exactly the labels it would have built itself (#978).
    pub(super) fn steward_prepare_regions(&mut self, ids: &[EntityId]) {
        let mut stale: Vec<_> = ids
            .iter()
            .filter_map(|&id| {
                let home = self.economy.steward_homes.get(&id)?;
                let zone = home.walking.clone().filter(|_| home.regions.is_none())?;
                Some((id, zone, None))
            })
            .collect();
        crate::game_world::parallel::par_each_mut(&mut stale, |(id, zone, labels)| {
            *labels = zone.regions(*id);
        });
        for (id, _, labels) in stale {
            if let (Some(home), Some((bounds, labels))) =
                (self.economy.steward_homes.get_mut(&id), labels)
            {
                home.regions = Some(Arc::new(Regions { bounds, labels }));
            }
        }
    }

    pub(super) fn steward_ensure_regions(&mut self, id: EntityId) {
        let Some(home) = self.economy.steward_homes.get_mut(&id) else {
            return;
        };
        if home.regions.is_none()
            && let Some((bounds, labels)) = home.walking.as_ref().and_then(|zone| zone.regions(id))
        {
            home.regions = Some(Arc::new(Regions { bounds, labels }));
        }
    }
}

#[cfg(test)]
impl GameWorld {
    /// Test hook: label every tile within `margin` of `rect` as its own
    /// component, or restore ordinary labelling when `rect` is `None`.
    pub(crate) fn steward_cut_territory(&mut self, id: EntityId, rect: Option<TileRect>) -> bool {
        self.steward_ensure_regions(id);
        let Some(home) = self.economy.steward_homes.get_mut(&id) else {
            return false;
        };
        let Some(rect) = rect else {
            home.regions = None;
            return true;
        };
        let Some(old) = home.regions.as_ref() else {
            return false;
        };
        let mut labels = old.labels.clone();
        let width = old.bounds.width();
        for y in 0..old.bounds.height() {
            for x in 0..width {
                let (tx, ty) = (old.bounds.min.x + x, old.bounds.min.y + y);
                let near = tx >= rect.min.x - 6
                    && tx <= rect.max.x + 6
                    && ty >= rect.min.y - 6
                    && ty <= rect.max.y + 6;
                if near && labels[(y * width + x) as usize] != 0 {
                    labels[(y * width + x) as usize] = u32::MAX;
                }
            }
        }
        home.regions = Some(Arc::new(Regions {
            bounds: old.bounds,
            labels,
        }));
        true
    }
}

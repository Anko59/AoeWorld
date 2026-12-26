//! Dispatch a named, available builder. Try the nearest Steward's people
//! and a rotating slice of the player's index, even for an isolated Castle.
use super::*;
use aoe_core::TileRect;

#[cfg(test)]
#[path = "tests/crew.rs"]
mod tests;

pub(super) struct Crew {
    workers: Vec<(bool, TileCoord, EntityId)>,
    /// Ground around sites that none of them could reach.
    cut_off: BTreeSet<(u32, u16)>,
}

impl GameWorld {
    /// Ordinary dispatch serves nearby sites. A remote foundation has
    /// nobody nearby when its original builder is lost or called away.
    pub(super) fn resume_provincial_work(
        &self,
        player: PlayerId,
        sites: &Sites,
        id: EntityId,
        plan: &mut Plan,
    ) {
        if self.economy.builders.assigned_count(id) != 0 {
            return;
        }
        let Some(b) = self.building(id) else {
            return;
        };
        let area = b.footprint;
        let resumed = if self.office_danger_at(player, area.min) {
            Err(GovernorStop::Danger)
        } else if self.foundation_has_blocker(id) {
            Err(GovernorStop::Obstructed)
        } else {
            self.governor_crew(player, sites, area.min, &mut plan.work)
                .builder(self, player, area, &mut plan.work)
                .map(|builder| Action::Resume(id, builder))
                .ok_or(GovernorStop::NoBuilder)
        };
        plan.attempt(funds::site_of(b.kind), resumed);
    }

    pub(super) fn governor_turn(&self) -> usize {
        (self.tick.0 / (u64::from(self.config.tick_hz) * PERIOD_SECONDS)) as usize
    }

    pub(super) fn governor_crew(
        &self,
        player: PlayerId,
        sites: &Sites,
        near: TileCoord,
        work: &mut u64,
    ) -> Crew {
        let local = sites
            .towns
            .iter()
            .filter_map(|t| Some((distance(near, t.at), t.steward?)))
            .min()
            .and_then(|(_, id)| self.economy.steward_homes.get(&id));
        let mut workers = Vec::new();
        // One domain's worth at a time. No villager is permanently
        // excluded, and a quiet province never reads the roster at all.
        for ids in [
            local.map(|h| &h.workers),
            self.economy.villagers.get(&player),
        ]
        .into_iter()
        .flatten()
        .filter(|ids| !ids.is_empty())
        {
            let width = crate::STEWARD_RULES.max_villagers;
            let page = self.governor_turn() % ids.len().div_ceil(width);
            for &id in ids.iter().skip(page * width).take(width) {
                *work += 1;
                if let Some((busy, at)) = self.available_hand(id)
                    && (!busy || self.steward_controller(id).is_some())
                    && !self.office_danger_at(player, at)
                {
                    workers.push((busy, at, id));
                }
            }
        }
        Crew {
            workers,
            cut_off: BTreeSet::new(),
        }
    }
}

impl Crew {
    pub(super) fn is_empty(&self) -> bool {
        self.workers.is_empty()
    }

    /// Land components shared by several applicants need one reach query.
    pub(super) fn builder(
        &mut self,
        world: &GameWorld,
        player: PlayerId,
        area: TileRect,
        work: &mut u64,
    ) -> Option<EntityId> {
        let bucket = aoe_map::LandBucket::for_radius(UnitKind::Villager.collision_radius())?;
        // A site on ground already found out of reach is not asked about
        // again. The next one can lie on the other side of the wall.
        let (min, max) = (area.min, area.max);
        let around: BTreeSet<_> = [
            (min.x - 1, min.y - 1),
            (max.x, min.y - 1),
            (min.x - 1, max.y),
            (max.x, max.y),
        ]
        .into_iter()
        .filter_map(|(x, y)| world.land_ground(bucket, TileCoord::new(x, y)))
        .collect();
        // Corners provide a cheap miss, not proof about an entire side.
        // Match foundation_reach's complete ring before rejecting a site.
        if !around.is_empty()
            && around.is_subset(&self.cut_off)
            && crate::game_world::economy::placement::perimeter(area)
                .into_iter()
                .filter(|&tile| world.tile_passable(tile))
                .all(|tile| {
                    world
                        .land_ground(bucket, tile)
                        .is_some_and(|ground| self.cut_off.contains(&ground))
                })
        {
            return None;
        }
        // In open terrain the first candidate suffices. Group by land
        // component only after a failed route, and try the other shores.
        let key =
            |&(busy, at, id): &(bool, TileCoord, EntityId)| (busy, distance(at, area.min), id);
        *work += self.workers.len() as u64;
        let &(_, _, first) = self.workers.iter().min_by_key(|w| key(w))?;
        let reaches = |id| world.validate_builders_reach(player, &[id], area).is_ok();
        if reaches(first) {
            return Some(first);
        }
        let ground = |id| {
            let u = world.unit(id)?;
            let from = world.route_origin(u.kind, u.position).tile_floor();
            world.land_ground(bucket, from)
        };
        let mut blocked: BTreeSet<_> = ground(first).into_iter().collect();
        self.workers.sort_unstable_by_key(key);
        self.workers.dedup_by_key(|w| w.2);
        let found = self.workers.iter().find_map(|&(_, _, id)| {
            *work += 1;
            (id != first && ground(id).is_none_or(|g| blocked.insert(g)) && reaches(id))
                .then_some(id)
        });
        if found.is_none() {
            self.cut_off.extend(around);
        }
        found
    }
}

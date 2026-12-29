//! Laying a way: straight runs of road foundations, from the network on.
use super::*;
use crate::{EconomyError, GameWorldError};

/// Reference ticks a Vassal's works have to hire for new foundations before
/// a crew is named.
const HIRING: u64 = 400;

impl GameWorld {
    pub(super) fn lay_main_roads(&mut self, player: PlayerId, changed: &mut Vec<EntityId>) {
        let Some(mut realm) = self.economy.main_roads.realms.remove(&player) else {
            return;
        };
        let buildings = &self.economy.buildings;
        realm.sites.retain(|site| {
            buildings
                .get(site)
                .is_some_and(|b| b.player == player && b.hp > 0 && !b.is_complete())
        });
        if realm.survey.is_none() && !realm.way.is_empty() {
            self.extend_main_road(player, &mut realm);
        }
        if !realm.sites.is_empty() {
            self.staff_main_road(player, &mut realm, changed);
        }
        self.economy.main_roads.realms.insert(player, realm);
    }

    /// Places the next runs of the way, as far as the stock and the
    /// foundations in work allow.
    fn extend_main_road(&mut self, player: PlayerId, realm: &mut Realm) {
        loop {
            while realm
                .way
                .front()
                .is_some_and(|&tile| self.road_tile(player, tile).stands())
            {
                realm.way.pop_front();
            }
            let Some(&from) = realm.way.front() else {
                // Joined: look for the next town.
                realm.dirty = true;
                return;
            };
            if self.office_danger_at(player, from) {
                return;
            }
            let Some(works) = self.road_works(player, from) else {
                return;
            };
            if works.holder.is_none()
                && (!self.steward_at_work(player) || self.road_hands(player) == 0)
            {
                return;
            }
            if !self.road_fits(player, from, &realm.refused) {
                realm.way.clear();
                realm.dirty = true;
                return;
            }
            let room = works.limit.saturating_sub(realm.sites.len());
            let mut run = self.straight_run(player, realm, room);
            let cost = self.building_cost(player, BuildingKind::Road);
            let Some(state) = self.player_economy(player) else {
                return;
            };
            let free = state.manager_funds();
            let paid = (1..=run.len()).rev().find(|&n| {
                free.into_iter()
                    .zip(cost.amounts())
                    .all(|(have, price)| have >= price.saturating_mul(n as u32))
            });
            let Some(paid) = paid else {
                if !run.is_empty() {
                    let _ = self.check_manager_funds(player, cost);
                }
                return;
            };
            run.truncate(paid);
            if !self.lay_run(player, realm, works, &run) {
                return;
            }
        }
    }

    /// The tiles at the head of the way that lie on one line, at most `room`.
    fn straight_run(&self, player: PlayerId, realm: &Realm, room: usize) -> Vec<TileCoord> {
        let step = |a: TileCoord, b: TileCoord| (b.x - a.x, b.y - a.y);
        let mut run: Vec<TileCoord> = Vec::new();
        for &tile in realm.way.iter().take(room) {
            if let Some(&last) = run.last() {
                let (dx, dy) = step(last, tile);
                if dx.abs().max(dy.abs()) != 1
                    || (run.len() > 1 && step(run[0], run[1]) != (dx, dy))
                    || !self.road_fits(player, tile, &realm.refused)
                {
                    break;
                }
            }
            run.push(tile);
        }
        run
    }

    /// Places one run; false when the laying stops here for now.
    fn lay_run(
        &mut self,
        player: PlayerId,
        realm: &mut Realm,
        works: RoadWorks,
        run: &[TileCoord],
    ) -> bool {
        let (from, mut to) = (run[0], run[run.len() - 1]);
        self.record_order_decisions(1);
        let mut laid = self.issue_build_wall(player, &[], BuildingKind::Road, from, to, false);
        if from != to
            && matches!(
                laid,
                Err(EconomyError::InvalidFootprint | EconomyError::UnexploredFootprint)
            )
        {
            // One tile of the run does not fit: go on to it tile by tile.
            to = from;
            laid = self.issue_build_wall(player, &[], BuildingKind::Road, from, to, false);
        }
        match laid {
            Ok(ids) => {
                if works.holder.is_some() {
                    self.queue_foundations(&ids, works.holder);
                }
                if realm.sites.is_empty() {
                    let wait = works.holder.map_or(0, |_| self.config.ticks(HIRING));
                    realm.crew_at = self.tick.0 + wait;
                }
                self.route_metrics.main_road_tiles += ids.len() as u64;
                realm.way.drain(..ids.len());
                realm.sites.extend(ids);
                true
            }
            Err(EconomyError::InvalidFootprint | EconomyError::UnexploredFootprint) => {
                realm.refused.insert(from);
                realm.way.clear();
                realm.dirty = true;
                false
            }
            Err(EconomyError::Movement(GameWorldError::Unreachable)) => {
                // No villager can walk there now: ask again after a while.
                realm.way.clear();
                realm.blocked = true;
                realm.retry_at = Some(self.tick.0 + self.config.ticks(REST));
                false
            }
            Err(_) => false,
        }
    }
}

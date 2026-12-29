//! Two paid agents per Ranger. Only the exact Castle order placed by this
//! Ranger joins its patrol. A player's own Spies are never conscripted.
use super::distance;
use crate::{BuildingKind, GameWorld, ProductionKind, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord};
use serde::{Deserialize, Serialize};

const REPLACE_SECONDS: u64 = 30;
const REVIEW_SECONDS: u64 = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Patrol {
    pub(crate) agents: [Option<Agent>; 2],
    request: Option<(EntityId, u64)>,
    hire_at: u64,
    review_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Agent {
    pub(crate) id: EntityId,
    pub(super) post: Option<Post>,
    pub(super) soldiers: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Post {
    pub(super) realm: PlayerId,
    pub(super) focus: TileCoord,
    pub(super) lookout: TileCoord,
    pub(super) site: Option<EntityId>,
}

impl Patrol {
    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        self.hire_at = at(self.hire_at);
        self.review_at = at(self.review_at);
    }

    pub(super) fn remove(&mut self, id: EntityId) {
        for slot in &mut self.agents {
            if slot.is_some_and(|spy| spy.id == id) {
                *slot = None;
            }
        }
    }
}

impl GameWorld {
    pub(crate) fn restore_patrol(&mut self, id: EntityId, mut patrol: Patrol) {
        let Some(ranger) = self.economy.rangers.records.get(&id) else {
            return;
        };
        let player = ranger.player;
        for slot in &mut patrol.agents {
            let Some(agent) = slot else { continue };
            if self
                .unit(agent.id)
                .is_none_or(|u| u.hp == 0 || u.player != player || u.kind != UnitKind::Spy)
                || self.ranger_of(agent.id).is_some()
                || self.economy.rangers.released.contains(&agent.id)
            {
                *slot = None;
                continue;
            }
            self.economy.rangers.crewed.insert(agent.id, id);
        }
        if let Some(record) = self.economy.rangers.records.get_mut(&id) {
            record.patrol = patrol;
        }
    }

    pub(crate) fn ranger_lost_spy(&mut self, spy: EntityId) {
        let Some(id) = self.economy.rangers.crewed.remove(&spy) else {
            return;
        };
        if let Some(record) = self.economy.rangers.records.get_mut(&id) {
            record.patrol.remove(spy);
            record.patrol.hire_at = self.tick.0 + REPLACE_SECONDS * u64::from(self.config.tick_hz);
        }
    }

    pub(crate) fn ranger_recruit(
        &mut self,
        player: PlayerId,
        castle: EntityId,
        entry: u64,
        spy: EntityId,
    ) -> bool {
        let rangers = &mut self.economy.rangers;
        let Some(&id) = rangers
            .by_player
            .get(&player)
            .into_iter()
            .flatten()
            .find(|id| {
                rangers
                    .records
                    .get(id)
                    .is_some_and(|r| r.patrol.request == Some((castle, entry)))
            })
        else {
            return false;
        };
        let Some(record) = rangers.records.get_mut(&id) else {
            return false;
        };
        let patrol = &mut record.patrol;
        patrol.request = None;
        let Some(slot) = patrol.agents.iter_mut().find(|s| s.is_none()) else {
            return false;
        };
        *slot = Some(Agent {
            id: spy,
            post: None,
            soldiers: 0,
        });
        patrol.review_at = 0;
        rangers.crewed.insert(spy, id);
        true
    }

    fn hire_spy(&mut self, player: PlayerId, home: TileCoord, patrol: &mut Patrol) {
        if patrol.agents.iter().all(Option::is_some) || self.tick.0 < patrol.hire_at {
            return;
        }
        if let Some((id, entry)) = patrol.request
            && self.economy.buildings.get(&id).is_some_and(|b| {
                b.player == player
                    && b.production_queue
                        .iter()
                        .any(|e| e.id == entry && e.kind == ProductionKind::Unit(UnitKind::Spy))
            })
        {
            return;
        }
        patrol.request = None;
        let site = self
            .player_buildings_of(player, BuildingKind::Castle)
            .filter(|b| b.is_complete() && b.production_queue.is_empty())
            .min_by_key(|b| (distance(home, b.footprint.min), b.id))
            .map(|b| b.id);
        if let Some(site) = site
            && self.issue_train(player, site, UnitKind::Spy).is_ok()
        {
            patrol.request = self
                .economy
                .buildings
                .get(&site)
                .and_then(|b| b.production_queue.front())
                .map(|e| (site, e.id));
        }
    }

    pub(super) fn send_spies(
        &mut self,
        id: EntityId,
        player: PlayerId,
        here: TileCoord,
        muster: Option<(PlayerId, TileCoord)>,
    ) {
        let Some(record) = self.economy.rangers.records.get(&id) else {
            return;
        };
        let mut patrol = record.patrol;
        let before = patrol;
        self.hire_spy(player, here, &mut patrol);
        if patrol.agents.iter().any(Option::is_some) {
            let home = self
                .king(player)
                .and_then(|(_, site)| self.economy.buildings.get(&site?))
                .map_or(here, |b| b.footprint.min);
            if self.tick.0 >= patrol.review_at
                || muster.is_some_and(|(realm, _)| {
                    !patrol
                        .agents
                        .iter()
                        .flatten()
                        .any(|a| a.post.is_some_and(|p| p.realm == realm && p.site.is_none()))
                })
                || patrol.agents.iter().flatten().any(|a| {
                    a.post
                        .is_some_and(|post| !self.watch_realm(player, post.realm))
                })
            {
                self.assign_posts(player, home, &mut patrol, muster);
                patrol.review_at = self.tick.0 + REVIEW_SECONDS * u64::from(self.config.tick_hz);
            }
            for agent in patrol.agents.iter_mut().flatten() {
                self.spy_watch(player, id, home, agent);
            }
        }
        if before != patrol
            && let Some(record) = self.economy.rangers.records.get_mut(&id)
        {
            record.patrol = patrol;
        }
    }
}

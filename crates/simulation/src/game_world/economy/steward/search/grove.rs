//! A group of villagers without work funds one expedition together.
//! Unseen AI towns only. Retain the same centre-out coverage cursor
//! and discover the other kinds along the way. A failed tree costs one
//! order in this batch irrespective of the size of the queue.
use super::*;
use expedition::{CHECKS, Stand, probe_stand};

impl GameWorld {
    pub(in super::super) fn steward_woodlot(
        &mut self,
        waiting: &mut Vec<EntityId>,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let kind = ResourceKind::Wood;
        let shortage = self.player_economy(s.player).is_some_and(|p| {
            matches!(p.age, crate::Age::Dark | crate::Age::Feudal)
                && p.stockpile.wood < crate::BuildingKind::Market.rules().cost.wood
        }) && self.recent_deliveries(s.player)[kind as usize] == 0;
        let field = self.building_cost(s.player, crate::BuildingKind::Farm).wood;
        // Old kingdoms exhaust the woods within their original borders.
        // Let unemployed hands take a long trip when they cannot afford
        // a single new farm. A little wood delivered last minute need not
        // end a famine. Leave working miners and ordinary trade alone.
        let seeking = shortage
            || (!waiting.is_empty()
                && self
                    .player_economy(s.player)
                    .is_some_and(|p| p.stockpile.wood < field));
        if (waiting.is_empty() || s.home.walking.is_some()) && !shortage
            || !self.realm_knows_map(s.player)
            || self.vision.human_seats.contains(&s.player)
            || !self.steward_domain_unwatched(s)
            || !s
                .buildings
                .iter()
                .any(|b| b.is_complete() && b.kind.accepts(kind))
            || s.home.settings.weights[kind as usize] == 0
            || !seeking
                && self
                    .steward_priority(s.player, s.home.settings.weights)
                    .is_none_or(|p| {
                        // In a food shortage a new field still costs timber.
                        match p.kinds()[0] {
                            ResourceKind::Wood => false,
                            ResourceKind::Food => self
                                .player_economy(s.player)
                                .is_none_or(|p| p.stockpile.wood >= field),
                            _ => true,
                        }
                    })
        {
            return false;
        }
        let span = self.steward_span("steward_grove");
        let eligible = |worker: &EntityId| {
            let home = &self.economy.steward_homes[&s.steward];
            !home.held_jobs.contains_key(worker)
                && !home.stalls.contains_key(worker)
                && !self.economy.gatherers.contains_key(worker)
                && self.unit(*worker).is_some_and(|u| u.carried.is_none())
                && self.steward_worker_idle(*worker, s.steward)
        };
        let mut crew: Vec<_> = waiting.iter().copied().filter(eligible).collect();
        if shortage {
            self.recruit_woodcutters(s, &mut crew);
        }
        // Asked for one shut in, the survey would find no tree for anybody.
        let home = &self.economy.steward_homes[&s.steward];
        let shut_in = |worker: &EntityId| home.unemployed.get(worker).is_some_and(|u| u.closed_in);
        let free = crew.iter().find(|&worker| !shut_in(worker));
        let Some(&first) = free.or(crew.first()) else {
            return false;
        };
        self.lab_crew(s, &crew);
        self.route_metrics.wood_surveys += 1;
        let mut trees = std::mem::take(&mut s.home.resources.local_trees);
        trees.retain(|n| {
            self.steward_node_known(*n, s) && self.known_work_slot(n.id, n.kind, first)
        });
        // Empty ground is cheap on the prepared sparse atlas. Stop at
        // a stand with room, or resume in a new band next meeting.
        let limit = (crew.len() + 4).min(24);
        if trees.is_empty() {
            for _ in 0..128 {
                if !self.steward_discovery_block(s, budget, work, false, |world, node| {
                    if node.kind == kind && world.known_work_slot(node.id, node.kind, first) {
                        trees.push(node);
                    }
                }) || trees.len() >= limit
                {
                    break;
                }
            }
        }
        if seeking {
            // Reserve two checks for the expedition once every local offer failed.
            let mut local = CHECKS / 2;
            let mut asked = std::collections::BTreeSet::new();
            match probe_stand(&trees, &mut local, |tree| {
                self.timber_probe(first, tree, &mut asked, work)
            }) {
                Stand::Resume(next) => {
                    s.home.resources.local_trees = trees.split_off(next);
                    self.remember_survey(s);
                    return true;
                }
                Stand::Found(index) => {
                    trees.drain(..index);
                }
                Stand::Exhausted => {
                    trees = self.timber_expedition(
                        first,
                        crew.len(),
                        CHECKS - CHECKS / 2 + local,
                        s,
                        budget,
                        work,
                    );
                }
            }
        }
        self.remember_survey(s);
        // A tree at the far end of a valley is useful if a camp
        // is there too. Rank by the first trip's outward walk and
        // both legs to the depot. Use the same distance measures as
        // the trip calculation. Keep real slot and route validation.
        let mut bids = Vec::new();
        for node in trees {
            let Some(depot) = self
                .nearest_land_dropoff(s.player, node.tile, kind, false)
                .and_then(|id| self.building(id))
            else {
                continue;
            };
            let ring =
                crate::game_world::economy::dropoff::ring_distance(depot.footprint, node.tile)
                    .isqrt();
            bids.push((ring, node));
        }
        self.lab_bids(s, bids.len());
        let mut taken = std::collections::BTreeSet::new();
        let mut ranked = Vec::with_capacity(bids.len());
        for worker in crew {
            if !shortage && !self.steward_worker_idle(worker, s.steward) {
                continue;
            }
            let Some(unit) = self.unit(worker) else {
                continue;
            };
            let from = unit.position.tile_floor();
            let walk = self.office_clock(&unit);
            ranked.clear();
            for (index, (ring, node)) in bids.iter().enumerate() {
                let tiles = from
                    .x
                    .abs_diff(node.tile.x)
                    .max(from.y.abs_diff(node.tile.y));
                let total = walk(u64::from(tiles)) + 2 * walk(*ring);
                ranked.push((total, node.id, index));
            }
            let limit = 120 * u64::from(self.config.tick_hz);
            ranked.sort_unstable();
            let reachable = ranked.partition_point(|bid| bid.0 <= limit);
            self.route_metrics.distant_timber += (bids.len() - reachable) as u64;
            // Try this worker's bids in order; the accepted tree stays for the
            // next worker, the refused ones do not. One he cannot walk to
            // stays: that says where he stands, not what the tree is worth.
            self.lab_outcome(s, worker, "distance limit");
            let mut spent = Vec::new();
            for &(_, _, index) in ranked
                .iter()
                .take(if seeking { bids.len() } else { reachable })
            {
                let (_, node) = bids[index];
                if !budget.inspect(work, 1) || !self.known_work_slot(node.id, node.kind, worker) {
                    self.lab_outcome(s, worker, "slots or budget");
                    spent.push(index);
                    continue;
                }
                if self.walking_resource_refused_noted(worker, node.tile, &mut s.no_way) {
                    self.lab_outcome(s, worker, "unreachable");
                    self.route_metrics.unsent_gathers += 1;
                    continue;
                }
                let accepted = self
                    .gather_order(s.player, worker, node.id, seeking)
                    .is_ok();
                budget.order(work, Errand::Gather, accepted);
                self.steward_resource_result(worker, kind, node.id, accepted, s);
                if !accepted {
                    self.lab_outcome(s, worker, "refused");
                    self.route_metrics.tree_refusals += 1;
                    spent.push(index);
                    continue;
                }
                self.lab_outcome(s, worker, "hired then idle");
                self.count_woodlot(worker);
                self.route_metrics.tree_hires += 1;
                self.economy.stewards.relocated.remove(&worker);
                if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                    home.unemployed.remove(&worker);
                }
                self.claim_steward_worker(s.steward, worker, kind);
                s.forget_jobs();
                changed.push(worker);
                taken.insert(worker);
                // The next villager checks its remaining places again.
                break;
            }
            // From the back, so the other indices stay right.
            spent.sort_unstable_by_key(|&index| std::cmp::Reverse(index));
            for index in spent {
                bids.swap_remove(index);
            }
            if bids.is_empty() {
                break;
            }
        }
        waiting.retain(|worker| !taken.contains(worker));
        drop(span);
        true
    }
}

impl GameWorld {
    pub(super) fn remember_survey(&mut self, s: &Snapshot) {
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.resources = s.home.resources.clone();
        }
    }

    pub(super) fn steward_discovery_block(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        prune: bool,
        mut offer: impl FnMut(&Self, ResourceNode),
    ) -> bool {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return false;
        };
        budget.search(work);
        if prune {
            // Keep full caches from permanently hiding later live candidates.
            for kind in super::super::priority::KINDS {
                let mut candidates =
                    std::mem::take(&mut s.home.resources.candidates[kind as usize]);
                candidates.retain(|node| {
                    budget.queried_nodes(work, 1);
                    self.steward_node_known(*node, s)
                });
                s.home.resources.candidates[kind as usize] = candidates;
            }
        }
        let center = s.home.center.tile_floor();
        let r = STEWARD_RULES.radius_tiles;
        let rings = (r as usize).div_ceil(BLOCK_TILES as usize) + 1;
        let count = (2 * rings + 1).pow(2);
        let cursor = s.home.resources.after % count;
        let (dx, dy) = block_offset(cursor);
        let block = (
            center.x.div_euclid(BLOCK_TILES) + dx,
            center.y.div_euclid(BLOCK_TILES) + dy,
        );
        s.home.resources.after = (cursor + 1) % count;
        work.resource_blocks += 1;
        let nodes = self.block_resource_nodes(generator, overlay, block);
        for node in nodes.iter().copied() {
            budget.queried_nodes(work, 1);
            self.steward_remember_fish(node, s, budget, work);
            if !self.steward_node_known(node, s) {
                continue;
            }
            if self.steward_node_closed(node.tile, s) {
                self.route_metrics.closed_trees += u64::from(node.kind != ResourceKind::Food);
                continue;
            }
            offer(self, node);
            let candidates = &mut s.home.resources.candidates[node.kind as usize];
            if candidates.iter().any(|old| {
                budget.queried_nodes(work, 1);
                old.id == node.id
            }) {
                continue;
            }
            append_candidate(candidates, node);
        }
        true
    }
}

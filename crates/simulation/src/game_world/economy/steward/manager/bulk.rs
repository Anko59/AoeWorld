//! Office mode for a Steward's idle villagers (issue 1524 W2 item 4, #1370
//! B2c). Where no person watches any of a domain, its job offers are the
//! nodes it already knows (this visit's finds and its discovered queue),
//! each good for as many workers as it has work slots, and an idle villager
//! takes the first one of the most wanted kind, preferring less crowded
//! trees for wood. No map search per villager.
//! The visit's first idle villager still takes the full job search, which
//! builds houses, camps and farms and refills the offers; so does any
//! villager whose most wanted kind is Food (farms are chosen per plot), and
//! one carrying a load or holding a job. A villager no offer fits waits for
//! the next visit, whose discovery the idle count funds.
use super::super::construction::CAMP_DISTANCE_SQUARED;
use super::*;
use crate::STEWARD_RULES;
use crate::game_world::economy::dropoff::ring_distance;
use crate::game_world::economy::gathering::WorkTarget;
use aoe_map::{ResourceKind, ResourceNode};

impl GameWorld {
    /// No person watches any tile of this domain, and office mode plays.
    pub(in crate::game_world::economy::steward) fn steward_domain_unwatched(
        &self,
        s: &Snapshot,
    ) -> bool {
        let center = s.home.center.tile_floor();
        let r = STEWARD_RULES.radius_tiles;
        !self.vision.human_seats.is_empty()
            && !self.economy.no_trips
            && !self.watched_rect(aoe_core::TileRect::from_xywh(
                center.x - r,
                center.y - r,
                2 * r + 1,
                2 * r + 1,
            ))
    }

    /// An idle villager's job from the domain's known offers; None when no
    /// offer fits before Food in the domain's wishes, and Some(None) when
    /// the full search must decide (Food first, a load, a held job).
    pub(in crate::game_world::economy::steward) fn steward_bulk_job(
        &mut self,
        worker: EntityId,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        refreshed: &mut bool,
    ) -> Option<Option<ResourceKind>> {
        let unit = self.unit(worker)?;
        if unit.carried.is_some()
            || self.economy.steward_homes[&s.steward]
                .held_jobs
                .contains_key(&worker)
        {
            return Some(None);
        }
        let priority = self.steward_priority(s.player, s.home.settings.weights)?;
        for kind in priority.kinds() {
            if kind == ResourceKind::Food {
                return Some(None);
            }
            if s.avoid.is_some_and(|a| a.avoid_kind == Some(kind))
                || !s
                    .buildings
                    .iter()
                    .any(|b| b.is_complete() && b.kind.accepts(kind))
            {
                continue;
            }
            let mut offers: Vec<ResourceNode> = s.offers[kind as usize].clone();
            for node in &s.home.resources.candidates[kind as usize] {
                if !offers.iter().any(|o| o.id == node.id) {
                    offers.push(*node);
                }
            }
            // Prefer a short haul to a finished drop-off, then spread
            // cutters. A crew sharing one tree can lose several unfinished
            // trips when it runs out. Busy trees remain a fallback.
            if kind == ResourceKind::Wood {
                if !budget.inspect(work, offers.len()) {
                    return None;
                }
                offers.sort_by_cached_key(|node| {
                    let close = s.buildings.iter().any(|b| {
                        b.is_complete()
                            && b.kind != BuildingKind::Dock
                            && b.kind.accepts(kind)
                            && ring_distance(b.footprint, node.tile) <= CAMP_DISTANCE_SQUARED
                    });
                    let cutters = self
                        .economy
                        .gatherers
                        .count_target(WorkTarget::Node(node.id));
                    (!close, cutters)
                });
            }
            for node in offers {
                if !budget.inspect(work, 1) {
                    return None;
                }
                if !self.node_has_work_slot(node.id, worker)
                    || !self.steward_node_known(node, s)
                    || s.avoid.is_some_and(|a| a.avoid_tile == Some(node.tile))
                {
                    continue;
                }
                // Let one worker refresh the shared offers when the
                // best available tree is already crowded.
                if !*refreshed && self.tree_is_crowded(&node, None) {
                    *refreshed = true;
                    return Some(None);
                }
                if !budget.order(work) {
                    return None;
                }
                let accepted = self.issue_gather(s.player, worker, node.id).is_ok();
                self.steward_resource_result(worker, kind, node.id, accepted, s);
                if accepted {
                    return Some(Some(kind));
                }
            }
        }
        None
    }
}

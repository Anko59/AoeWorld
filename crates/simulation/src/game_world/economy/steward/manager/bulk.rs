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

/// Only valid between full searches within one visit. A full search may
/// discover a site, reorder the home queue or build a new depot. A hire
/// changes occupancy, so crowd ordering and slot checks remain live.
#[derive(Default)]
pub(in crate::game_world::economy::steward) struct Offers {
    rows: [Option<OfferRow>; 4],
}

struct OfferRow {
    depot: bool,
    /// The realm knows the whole map, so `Offer::known` holds for the visit.
    surveyed: bool,
    nodes: Vec<Offer>,
}

struct Offer {
    node: ResourceNode,
    order: usize,
    remote: bool,
    /// How many cut here, counted again for each worker.
    cutters: usize,
    /// Asked for the first worker who gets this far down the list.
    known: Option<bool>,
}

impl GameWorld {
    fn offers_for(&self, kind: ResourceKind, s: &Snapshot) -> OfferRow {
        let accepts = |b: &crate::GameBuilding| b.is_complete() && b.kind.accepts(kind);
        if !s.buildings.iter().any(accepts) {
            return OfferRow {
                depot: false,
                surveyed: false,
                nodes: Vec::new(),
            };
        }
        let mut sites = s.offers[kind as usize].clone();
        for node in &s.home.resources.candidates[kind as usize] {
            if !sites.iter().any(|o| o.id == node.id) {
                sites.push(*node);
            }
        }
        let nodes = sites
            .into_iter()
            .enumerate()
            .map(|(order, node)| {
                let remote = kind == ResourceKind::Wood
                    && !s.buildings.iter().any(|b| {
                        accepts(b)
                            && b.kind != BuildingKind::Dock
                            && ring_distance(b.footprint, node.tile) <= CAMP_DISTANCE_SQUARED
                    });
                Offer {
                    node,
                    order,
                    remote,
                    cutters: 0,
                    known: None,
                }
            })
            .collect();
        OfferRow {
            depot: true,
            surveyed: self.realm_knows_map(s.player),
            nodes,
        }
    }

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
        rows: &mut Offers,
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
            if s.avoid.is_some_and(|a| a.avoid_kind == Some(kind)) {
                continue;
            }
            s.trial.bulk |= 1 << (kind as u8);
            let row = rows.rows[kind as usize].get_or_insert_with(|| self.offers_for(kind, s));
            if !row.depot {
                continue;
            }
            if kind == ResourceKind::Wood {
                if !budget.inspect(work, row.nodes.len()) {
                    return None;
                }
                for offer in &mut row.nodes {
                    let tree = WorkTarget::Node(offer.node.id);
                    offer.cutters = self.economy.gatherers.count_target(tree);
                }
                // Restore original insertion order on every tie, even after
                // previous hires changed the number of cutters.
                row.nodes
                    .sort_unstable_by_key(|offer| (offer.remote, offer.cutters, offer.order));
            }
            for offer in &mut row.nodes {
                let node = offer.node;
                if !budget.inspect(work, 1) {
                    return None;
                }
                if !self.known_work_slot(node.id, node.kind, worker) {
                    continue;
                }
                let known = offer
                    .known
                    .unwrap_or_else(|| self.steward_node_known(node, s));
                offer.known = row.surveyed.then_some(known);
                if !known || s.avoid.is_some_and(|a| a.avoid_tile == Some(node.tile)) {
                    continue;
                }
                // Asked once for two pieces of ground. A refused order counts
                // as one of the visit's two, and the town then lays no field.
                if self.walking_resource_refused_noted(worker, node.tile, &mut s.no_way) {
                    self.route_metrics.unsent_gathers += 1;
                    continue;
                }
                // Let one worker refresh the shared offers when the
                // best available tree is already crowded.
                if !*refreshed && self.tree_is_crowded(&node, None) {
                    *refreshed = true;
                    return Some(None);
                }
                s.trial.offered |= 1 << (kind as u8);
                let accepted = self.issue_gather(s.player, worker, node.id).is_ok();
                budget.order(work, Errand::Gather, accepted);
                self.steward_resource_result(worker, kind, node.id, accepted, s);
                if accepted {
                    return Some(Some(kind));
                }
            }
        }
        None
    }
}

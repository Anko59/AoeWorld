//! One AI town visit can be hiring many idle villagers in the same
//! neighbourhood. Share a successful local survey while the node accepts
//! workers. A negative answer is local to this visit and this resource.
use super::*;

impl GameWorld {
    pub(in super::super) fn steward_resource(
        &mut self,
        worker: EntityId,
        kind: ResourceKind,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> Option<ResourceNode> {
        if s.home.walking.is_some()
            || self.vision.human_seats.contains(&s.player)
            || s.avoid.is_some()
            || s.home.resources.refused.contains_key(&worker)
            || !self.steward_domain_unwatched(s)
        {
            return self.survey_resource(worker, kind, s, budget, work);
        }
        let tile = self.unit(worker)?.position.tile_floor();
        let key = (kind as u8, tile.x.div_euclid(8), tile.y.div_euclid(8));
        if let Some(found) = s.prospects.get(&key).copied() {
            match found {
                Some(node)
                    if budget.inspect(work, 1) && self.steward_node_eligible(node, worker, s) =>
                {
                    self.route_metrics.shared_prospects += 1;
                    return Some(node);
                }
                None => {
                    self.route_metrics.shared_prospects += 1;
                    return None;
                }
                _ => {}
            }
        }
        let found = self.survey_resource(worker, kind, s, budget, work);
        s.prospects.insert(key, found);
        found
    }
}

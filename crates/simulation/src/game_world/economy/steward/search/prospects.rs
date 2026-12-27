//! One AI town visit can be hiring many idle villagers in the same
//! neighbourhood. Share a successful local survey while the node accepts
//! workers. A negative answer is local to this visit and this resource.
use super::*;
use crate::game_world::economy::placement::perimeter;
use aoe_core::{TileCoord, TileRect};
use aoe_map::LandBucket;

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

    /// Whether no way leads from the town to `tile`, a tree or a mine: it
    /// stands amid others, behind a wall or across water. The town's list is
    /// short, and an unseen town sends its idle villagers to every entry.
    pub(super) fn steward_node_closed(&self, tile: TileCoord, s: &mut Snapshot) -> bool {
        let mut beside = perimeter(TileRect::from_xywh(tile.x, tile.y, 1, 1));
        beside.retain(|&tile| self.tile_passable(tile));
        let kind = crate::UnitKind::Villager;
        let Some(bucket) = LandBucket::for_radius(kind.collision_radius()) else {
            return false;
        };
        if s.doors.is_none() {
            s.doors = Some(self.steward_doors(bucket, s));
        }
        let doors = s.doors.as_deref().unwrap_or_default();
        beside.is_empty()
            || !doors.is_empty()
                && doors.iter().all(|&from| {
                    self.land_closed_noted(s.player, bucket, from, &beside, &mut s.no_way)
                })
    }

    /// The pieces of ground a villager can work at `tile` from.
    pub(super) fn grounds_beside(&self, tile: TileCoord) -> Vec<(u32, u16)> {
        let bucket = LandBucket::for_radius(crate::UnitKind::Villager.collision_radius());
        let mut grounds: Vec<_> = perimeter(TileRect::from_xywh(tile.x, tile.y, 1, 1))
            .into_iter()
            .filter(|&tile| self.tile_passable(tile))
            .filter_map(|tile| self.land_ground(bucket?, tile))
            .collect();
        grounds.sort_unstable();
        grounds.dedup();
        grounds
    }

    /// The tiles beside the Town Center, one on each piece of ground.
    fn steward_doors(&self, bucket: LandBucket, s: &Snapshot) -> Vec<TileCoord> {
        let center = s.home.town_center;
        let Some(center) = center.and_then(|id| self.economy.buildings.get(&id)) else {
            return Vec::new();
        };
        let mut grounds = std::collections::BTreeSet::new();
        let mut doors = perimeter(center.footprint);
        doors.retain(|&tile| {
            self.tile_passable(tile)
                && self
                    .land_ground(bucket, tile)
                    .is_some_and(|ground| grounds.insert(ground))
        });
        doors
    }
}

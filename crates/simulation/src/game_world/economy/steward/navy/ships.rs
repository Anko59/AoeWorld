use super::*;
use crate::game_world::economy::gathering::ResourceSearchWork;
use aoe_map::ResourceKind;

impl GameWorld {
    pub(super) fn steward_fleet_jobs(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        let wants_food = self
            .steward_priority(s.player, s.home.settings.weights)
            .is_some_and(|p| p.kinds()[0] == ResourceKind::Food);
        let split = s
            .home
            .navy
            .after
            .map_or(0, |after| s.boats.partition_point(|u| u.id <= after));
        let boats: Vec<_> = s.boats[split..]
            .iter()
            .chain(&s.boats[..split])
            .copied()
            .collect();
        for boat in boats {
            if self.economy.stewards.manual.contains(&boat.id)
                || self
                    .steward_controller(boat.id)
                    .is_some_and(|id| id != s.steward)
            {
                continue;
            }
            // Existing fishing and trap work is adopted in place. Only the
            // natural shoal becomes known fish for the rest of the fleet.
            if let Some(task) = self.economy.gatherers.get(&boat.id)
                && (task.fish.is_some() || task.farm.is_some())
                && WorldPosition::from_tile_center(task.tile).is_ok_and(|at| s.home.owns_water(at))
            {
                let node = match (&self.terrain, task.fish) {
                    (Terrain::Map { generator, .. }, Some(_)) => {
                        generator.resource_by_id(task.node)
                    }
                    _ => None,
                };
                if let Some(node) = node
                    && budget.inspect(work, 1)
                {
                    self.steward_remember_fish(node, s, budget, work);
                }
                if !self.economy.steward_homes[&s.steward]
                    .navy
                    .ships
                    .contains(&boat.id)
                {
                    self.claim_steward_worker(s.steward, boat.id, ResourceKind::Food);
                }
                continue;
            }
            if self.economy.builders.get(&boat.id).is_some_and(|task| {
                self.building(task.building).is_some_and(|b| {
                    b.kind == BuildingKind::FishTrap && s.home.covers_shore(b.footprint, 0)
                })
            }) {
                if !self.economy.steward_homes[&s.steward]
                    .navy
                    .ships
                    .contains(&boat.id)
                {
                    self.claim_steward_worker(s.steward, boat.id, ResourceKind::Food);
                }
                continue;
            }
            if !self.steward_boat_idle(boat.id) {
                continue;
            }
            s.home.navy.after = Some(boat.id);
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                home.navy.after = Some(boat.id);
            }
            if boat.carried.is_some() {
                if budget.order(
                    work,
                    Errand::Other,
                    self.issue_cargo_return(boat.id).is_ok(),
                ) {
                    self.claim_steward_worker(s.steward, boat.id, ResourceKind::Food);
                    changed.push(boat.id);
                }
                continue;
            }
            if self.steward_trap_job(boat, s, budget, work)
                || self.steward_natural_fish(boat, s, budget, work)
                || (wants_food && self.steward_build_trap(boat, s, budget, work))
            {
                self.claim_steward_worker(s.steward, boat.id, ResourceKind::Food);
                changed.push(boat.id);
            }
        }
    }

    fn steward_natural_fish(
        &mut self,
        boat: GameUnit,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let avoid = self.economy.steward_homes[&s.steward]
            .stalls
            .get(&boat.id)
            .and_then(|stall| stall.avoid_tile);
        // Ships can discover an available shoal beside them immediately.
        budget.search(work);
        let mut counted = ResourceSearchWork::default();
        let nodes = self.nearest_resources_matching_counted::<KNOWN_FISH>(
            boat.position.tile_floor(),
            ResourceKind::Food,
            10,
            None,
            |node| {
                avoid != Some(node.tile)
                    && !self.fish_out_of_reach(s.player, node.id, boat.position.tile_floor())
                    && self.steward_fish_known(*node, s)
                    && self.known_work_slot(node.id, node.kind, boat.id)
            },
            &mut counted,
        );
        work.resource_blocks += counted.blocks;
        budget.queried_nodes(work, counted.nodes);
        for node in nodes.into_iter().flatten() {
            self.steward_remember_fish(node, s, budget, work);
        }
        let mut fish = s.home.navy.fish.clone();
        fish.sort_by_key(|node| {
            let from = boat.position.tile_floor();
            (
                from.x.abs_diff(node.tile.x).pow(2) + from.y.abs_diff(node.tile.y).pow(2),
                node.id,
            )
        });
        for node in fish {
            if !budget.inspect(work, 1) {
                break;
            }
            if avoid == Some(node.tile)
                || self.fish_out_of_reach(s.player, node.id, boat.position.tile_floor())
                || !self.known_work_slot(node.id, node.kind, boat.id)
            {
                continue;
            }
            let sent = self.issue_gather(s.player, boat.id, node.id);
            if budget.order(work, Errand::Gather, sent.is_ok()) {
                return true;
            }
        }
        false
    }
}

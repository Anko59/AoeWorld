//! Buildings the Steward does not plan, the most wanted first.
use super::super::{Ai, Turn, around, near, toward};
use super::{Town, build::plan};
use aoe_sdk::{BuildingKind, Economy, EntityId, ResourceKind, Tech, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    pub(super) fn raise_buildings(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        town: &Town<'_>,
        feudal_ready: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let (home, buildings, villagers) = (town.home, town.buildings, town.villagers);
        let (count, alarm) = (town.count, town.alarm);
        let (dark, castle, farmless) = (town.dark, town.castle, town.farmless);
        let school = town.school;
        self.finish_foundations(turn, villagers, buildings, busy);
        if town.total(BuildingKind::TownCenter) == 0 && castle {
            let wish = plan(BuildingKind::TownCenter, home, 24, 8);
            self.build(turn, wish, villagers, busy);
        }
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == BuildingKind::House && !b.complete())
            .count();
        let makers = town.done(school)
            + town.done(BuildingKind::TownCenter)
            + town.done(BuildingKind::ArcheryRange);
        let margin = 2 + 2 * makers as u32;
        let most = if castle { 5 } else { 2 };
        if eco.free_population() + 5 * (open_house as u32) < margin && open_house < most {
            let wish = plan(BuildingKind::House, home, 18, 1);
            self.build(turn, wish, villagers, busy);
        }
        let weak_wood = eco.state.recent_deliveries[1] < 70 && eco.stockpile().wood < 175;
        if (town.total(BuildingKind::LumberCamp) == 0
            || (weak_wood && count >= 14 && self.due("wood recovery", turn.now, 40 * turn.hz)))
            && let Some(at) = self.wood_line(turn, home, buildings)
        {
            let hands = if count < 6 { 1 } else { 2 };
            let wish = plan(BuildingKind::LumberCamp, at, 6, hands);
            self.build(turn, wish, villagers, busy);
        }
        if count >= 8 && town.total(BuildingKind::Mill) == 0 {
            let at = world
                .resources_in(Some(ResourceKind::Food), around(home, 16))
                .into_iter()
                .filter(|n| !world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id))
                .map_or(home, |n| n.tile);
            let wish = plan(BuildingKind::Mill, at, 8, 1);
            self.build(turn, wish, villagers, busy);
        }
        let farms = town.total(BuildingKind::Farm);
        let low_food_flow = eco.state.recent_deliveries[0] < (count as u64 * 8).max(85);
        let food_crisis = eco.stockpile().food < 155 && low_food_flow;
        let established =
            town.done(BuildingKind::Market) > 0 && town.done(BuildingKind::Blacksmith) > 0;
        let seed_goal = if dark || !established {
            count / 4
        } else {
            count * 2 / 5
        };
        let need_seed = !farmless
            && count >= 9
            && farms < seed_goal.min(24)
            && town.done(BuildingKind::Mill) > 0
            && farms < town.done(BuildingKind::Farm) + 2;
        if need_seed && food_crisis && self.due("seed", turn.now, 10 * turn.hz) {
            self.seed(turn, home, villagers, buildings, busy);
        }
        let stranded = dark && count >= 14 && !feudal_ready;
        let market_first = !dark && (farmless || (weak_wood && eco.stockpile().gold >= 250));
        if market_first
            && town.done(BuildingKind::Mill) > 0
            && town.total(BuildingKind::Market) == 0
        {
            let wish = plan(BuildingKind::Market, home, 24, 3);
            self.build(turn, wish, villagers, busy);
        }
        if town.advancing || !dark || stranded {
            if town.total(BuildingKind::Barracks) == 0 {
                let wish = plan(BuildingKind::Barracks, home, 22, 3);
                self.build(turn, wish, villagers, busy);
            }
            if town.total(BuildingKind::MiningCamp) == 0
                && let Some(gold) = world.nearest_resource(ResourceKind::Gold, home)
                && near(gold.tile, home, 45)
            {
                let wish = plan(BuildingKind::MiningCamp, gold.tile, 5, 2);
                self.build(turn, wish, villagers, busy);
            }
        }
        if !dark {
            if let Some(raid) = town.enemy_side
                && alarm >= 4
                && town.total(BuildingKind::WatchTower) == 0
                && town.total(BuildingKind::GuardTower) == 0
                && turn.has(turn.building_cost(BuildingKind::WatchTower))
            {
                let post = toward(home, raid, 8);
                let wish = plan(BuildingKind::WatchTower, post, 5, 4);
                self.build(turn, wish, villagers, busy);
            }
            if town.done(BuildingKind::Barracks) > 0
                && (town.total(BuildingKind::ArcheryRange) == 0
                    || (!castle
                        && alarm >= 4
                        && town.total(BuildingKind::ArcheryRange) == 1
                        && town.done(BuildingKind::Market) > 0))
            {
                let wish = plan(BuildingKind::ArcheryRange, home, 22, 3);
                self.build(turn, wish, villagers, busy);
            }
            if !market_first
                && town.done(BuildingKind::Mill) > 0
                && town.total(BuildingKind::Market) == 0
            {
                let wish = plan(BuildingKind::Market, home, 24, 3);
                self.build(turn, wish, villagers, busy);
            }
            if town.total(BuildingKind::Blacksmith) == 0 {
                let wish = plan(BuildingKind::Blacksmith, home, 24, 3);
                self.build(turn, wish, villagers, busy);
            }
            if (castle || town.studying(Tech::CastleAge))
                && town.total(school) < 2
                && town.total(school) == town.done(school)
            {
                let wish = plan(school, home, 25, 3);
                self.build(turn, wish, villagers, busy);
            }
        }
    }
}

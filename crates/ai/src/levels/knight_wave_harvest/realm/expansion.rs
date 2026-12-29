//! Fields, fresh camps, more Town Centers and the late buildings.
use super::super::{Ai, Turn, around, near, toward};
use super::{Town, build::plan};
use aoe_sdk::{BuildingKind, Economy, EntityId, ResourceKind, TileCoord, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// Fields in step with the town, spread round every drop-off.
    pub(super) fn sow_fields(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        town: &Town<'_>,
        saving: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let home = town.home;
        let (count, soldiers) = (town.count, town.soldiers);
        if !town.farmless && town.done(BuildingKind::Mill) > 0 && !town.dark {
            let farms = town.total(BuildingKind::Farm);
            let towns = town.total(BuildingKind::TownCenter);
            let berries: u32 = world
                .resources_in(Some(ResourceKind::Food), around(home, 17))
                .iter()
                .filter(|n| !world.known_water(n.tile))
                .map(|n| u32::from(n.remaining))
                .sum();
            let target = if town.castle {
                (8 * towns + soldiers / 14 + 8)
                    .max(count / 3)
                    .min(count * 44 / 100)
            } else if saving {
                count * 45 / 100
            } else {
                count * 39 / 100
            };
            let mut goal = target.saturating_sub((berries / 140) as usize);
            if eco.stockpile().food > 1400 {
                goal = goal.min(count / 4);
            }
            if eco.stockpile().food > 4000 {
                goal = goal.min(count / 10);
            }
            if eco.stockpile().food > 600 && town.total(BuildingKind::Market) == 0 {
                goal = 0;
            }
            if farms < goal && farms < town.done(BuildingKind::Farm) + 5 {
                self.field(turn, town.villagers, town.buildings, busy);
            }
        }
    }

    pub(super) fn expand(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        town: &Town<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let (home, buildings, villagers) = (town.home, town.buildings, town.villagers);
        let (count, soldiers) = (town.count, town.soldiers);
        let (enemy_side, school) = (town.enemy_side, town.school);
        if count >= 20 && self.due("new camps", turn.now, 24 * turn.hz) {
            self.new_camps(turn, eco, home, villagers, buildings, busy);
        }
        if town.castle {
            let towns = town.total(BuildingKind::TownCenter);
            let schools = town.total(school);
            if towns < 5
                && towns == town.done(BuildingKind::TownCenter)
                && count >= 26
                && (towns < 2 || (soldiers >= 12 && count >= 28 * towns))
                && turn.bank.stone >= turn.building_cost(BuildingKind::TownCenter).stone
            {
                let at = self.new_town(turn, home, towns, enemy_side);
                let wish = plan(BuildingKind::TownCenter, at, 12, 5);
                self.build(turn, wish, villagers, busy);
            }
            if town.total(BuildingKind::SiegeWorkshop) == 0 && soldiers >= 10 {
                let wish = plan(BuildingKind::SiegeWorkshop, home, 25, 3);
                self.build(turn, wish, villagers, busy);
            }
            let want = (count / 11).clamp(2, 12);
            if schools < want
                && schools == town.done(school)
                && schools >= 2
                && (schools <= soldiers / 5 + 2 || turn.bank.food >= 500)
                && turn.bank.wood >= 240
            {
                let wish = plan(school, home, 30, 3);
                self.build(turn, wish, villagers, busy);
            }
            let rich = turn.bank.wood >= 700 && turn.bank.food >= 900;
            if town.riders
                && soldiers >= 18
                && (town.total(BuildingKind::ArcheryRange) < 2
                    || rich && town.total(BuildingKind::ArcheryRange) < (count / 24).min(8))
            {
                let wish = plan(BuildingKind::ArcheryRange, home, 30, 3);
                self.build(turn, wish, villagers, busy);
            }
            if eco.stockpile().food > 2500
                && turn.bank.wood >= 400
                && town.total(BuildingKind::Barracks) < 4
                && town.total(BuildingKind::Barracks) == town.done(BuildingKind::Barracks)
            {
                let wish = plan(BuildingKind::Barracks, home, 30, 3);
                self.build(turn, wish, villagers, busy);
            }
            if town.total(BuildingKind::SiegeWorkshop) == 1 && count >= 90 {
                let wish = plan(BuildingKind::SiegeWorkshop, home, 30, 3);
                self.build(turn, wish, villagers, busy);
            }
            if towns >= 2
                && count >= 65
                && soldiers >= 20
                && town.total(BuildingKind::Castle) <= towns.min(3)
                && town.total(BuildingKind::Castle) == town.done(BuildingKind::Castle)
                && turn.has(turn.building_cost(BuildingKind::Castle))
            {
                let approach = enemy_side.or_else(|| {
                    self.known
                        .values()
                        .filter(|k| k.kind == BuildingKind::TownCenter)
                        .map(|k| k.center())
                        .min_by_key(|t| distance_squared(*t, home))
                });
                let at = approach.map_or(home, |t| toward(home, t, 14));
                let wish = plan(BuildingKind::Castle, at, 12, 6);
                self.build(turn, wish, villagers, busy);
            }
            if town.total(BuildingKind::University) == 0 && count >= 55 && soldiers >= 20 {
                let wish = plan(BuildingKind::University, home, 26, 3);
                self.build(turn, wish, villagers, busy);
            }
        }
    }

    /// Where another Town Center goes: beside gold a little away from the towns there are.
    fn new_town(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        towns: usize,
        threat: Option<TileCoord>,
    ) -> TileCoord {
        let world = turn.world;
        let mine = world.my_buildings(Some(BuildingKind::TownCenter));
        world
            .resources_in(Some(ResourceKind::Gold), around(home, 45))
            .into_iter()
            .filter(|n| {
                !near(n.tile, home, 19)
                    && !mine.iter().any(|t| near(t.center(), n.tile, 18))
                    && !self.known.values().any(|k| near(k.center(), n.tile, 25))
                    && threat.is_none_or(|t| !near(n.tile, t, 25))
            })
            .min_by_key(|n| (distance_squared(n.tile, home), n.id))
            .map_or(
                threat.map_or(
                    TileCoord::new(home.x + if towns == 1 { 16 } else { -16 }, home.y),
                    |t| toward(home, t, -17),
                ),
                |n| n.tile,
            )
    }
}

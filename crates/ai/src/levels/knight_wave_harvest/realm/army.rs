//! Training soldiers, rams, fishing ships and galleys.
use super::super::{Ai, Ask, Turn, around, near};
use aoe_sdk::{
    Age, Building, BuildingKind, Economy, Order, ResourceKind, TileCoord, Unit, UnitKind, rules,
};
use std::collections::BTreeMap;

impl Ai {
    pub(super) fn train(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        soldiers: usize,
        count: usize,
        school: BuildingKind,
    ) {
        let world = turn.world;
        let pick = |building: BuildingKind, line: UnitKind| {
            let options = match world.civilisation() {
                Some(c) => c.training_options(building, eco.age(), &turn.researched),
                None => rules::training_options(building, eco.age(), &turn.researched),
            };
            options
                .into_iter()
                .find(|k| rules::unit_profile(*k).line == line)
        };
        let dark = eco.age() == Age::Dark;
        let castle = eco.age() >= Age::Castle;
        let home = self.home.unwrap_or(TileCoord::new(0, 0));
        let mut lines = BTreeMap::<u16, usize>::new();
        for kind in world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military())
            .map(Unit::kind)
            .chain(buildings.iter().flat_map(|b| b.state.queued_units()))
        {
            *lines
                .entry(rules::unit_profile(kind).line as u16)
                .or_insert(0) += 1;
        }
        let of_line = |line: UnitKind| lines.get(&(line as u16)).copied().unwrap_or(0);
        let threats = world.visible_enemies();
        let raiders = threats
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), home, 38))
            .count();
        let antirider = threats
            .iter()
            .filter(|e| e.is_military() && rules::unit_profile(e.kind()).line == UnitKind::Spearman)
            .count();
        let cavalry = threats
            .iter()
            .filter(|e| {
                e.is_military() && rules::unit_counter_bonus(UnitKind::Spearman, e.kind()) > 5
            })
            .count();
        let ranged = threats
            .iter()
            .filter(|e| e.is_military() && rules::unit_profile(e.kind()).range >= 3)
            .count();
        let bowmen = of_line(UnitKind::Archer);
        let bow_goal = if !castle {
            if school == BuildingKind::ArcheryRange {
                10.max(raiders.min(20))
            } else {
                6.max(raiders.min(16))
            }
        } else if school == BuildingKind::ArcheryRange {
            usize::MAX
        } else {
            (soldiers / 6 + antirider / 2).clamp(6, 32)
        };
        let bow = pick(BuildingKind::ArcheryRange, UnitKind::Archer);
        let knight = pick(BuildingKind::Stable, UnitKind::Knight);
        let ram = pick(BuildingKind::SiegeWorkshop, UnitKind::BatteringRam);
        let skirm = pick(BuildingKind::ArcheryRange, UnitKind::Skirmisher);
        let spear = pick(
            BuildingKind::Barracks,
            if dark {
                UnitKind::Militia
            } else {
                UnitKind::Spearman
            },
        );
        let galley = [UnitKind::Galley, UnitKind::FireGalley]
            .into_iter()
            .find_map(|line| pick(BuildingKind::Dock, line));
        let fish = pick(BuildingKind::Dock, UnitKind::FishingShip);
        let fleet = world.my_units(Some(UnitKind::FishingShip)).len();
        let farms = buildings
            .iter()
            .filter(|b| b.kind() == BuildingKind::Farm && b.complete())
            .count();
        let farmless = world
            .civilisation()
            .is_some_and(|c| !c.building_available(BuildingKind::Farm));
        let fish_goal = if farmless {
            10
        } else if farms < count / 4 {
            4
        } else {
            0
        };
        let fish_needed = fleet < fish_goal
            && turn.bank.wood > 180
            && buildings
                .iter()
                .filter(|b| b.kind() == BuildingKind::Dock && b.complete())
                .any(|b| {
                    world
                        .resources_in(Some(ResourceKind::Food), around(b.center(), 22))
                        .iter()
                        .any(|n| world.known_water(n.tile))
                });
        let naval_target = self.known.values().any(|k| k.kind == BuildingKind::Dock);
        let warships = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && rules::unit_profile(u.kind()).naval)
            .count();
        let crowded = eco.state.food_upkeep_shortage || soldiers > 28 + count * 2;
        let mut room = eco.free_population() as usize;
        let mut makers: Vec<&Building> = buildings.iter().filter(|b| b.complete()).collect();
        makers.sort_by_key(|b| (b.state.production_queue.len(), b.kind() != school, b.id()));
        for b in makers {
            let queue = b.state.production_queue.len();
            // A full store is an army not yet standing.
            let deep = if turn.bank.food > 1500 && turn.bank.gold > 900 {
                4
            } else {
                1
            };
            if room == 0
                || queue > deep
                || (queue == 1 && (turn.bank.wood < 280 || turn.bank.gold < 300))
            {
                continue;
            }
            let kind = match b.kind() {
                BuildingKind::SiegeWorkshop
                    if of_line(UnitKind::BatteringRam) < (soldiers / 18 + 2).min(10)
                        && soldiers >= 9 =>
                {
                    ram
                }
                BuildingKind::Dock if fish_needed => fish,
                BuildingKind::Dock
                    if naval_target && soldiers >= 28 && warships < 8 && turn.bank.wood > 260 =>
                {
                    galley
                }
                _ if crowded => None,
                // Never Scouts: the war leaves them out and they only fill the population.
                BuildingKind::Stable => knight,
                BuildingKind::Barracks if eco.stockpile().food > 2500 && !dark => spear,
                BuildingKind::ArcheryRange
                    if (ranged >= 4 || turn.bank.gold < 45)
                        && of_line(UnitKind::Skirmisher) < (ranged / 3 + 2).min(24) =>
                {
                    skirm.or(bow)
                }
                BuildingKind::ArcheryRange if bowmen < bow_goal => bow.or(skirm),
                BuildingKind::Barracks
                    if (raiders >= 2 && soldiers < raiders + 4
                        || school == BuildingKind::ArcheryRange && cavalry >= 5)
                        && of_line(UnitKind::Spearman) + of_line(UnitKind::Militia)
                            < (cavalry / 2 + 3).min(24)
                        && (!dark || raiders >= 4) =>
                {
                    spear
                }
                _ => None,
            };
            if let Some(kind) = kind
                && turn.pay(turn.unit_cost(kind))
            {
                room -= 1;
                let order = Order::Train {
                    building: b.id(),
                    kind,
                };
                self.send(turn, order, Ask::Other);
            }
        }
    }
}

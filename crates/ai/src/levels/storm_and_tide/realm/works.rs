//! Barracks and mine, fields and towers, and the list of buildings.
use super::super::{Ai, Plot, Turn, near};
use super::{Day, State};
use aoe_sdk::{BuildingKind as B, Economy, EntityId, Tech};
use std::collections::BTreeSet;

impl Ai {
    /// Barracks and mine during the research, so that Ranges rise on its first day, and more
    /// Barracks for a full larder. Says whether the Feudal research runs.
    pub(super) fn schools(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        day: &Day<'_>,
        state: &State,
        busy: &mut BTreeSet<EntityId>,
    ) -> bool {
        let (home, count) = (day.town.home, day.town.count);
        let (villagers, buildings) = (day.town.villagers, day.town.buildings);
        let dark = day.dark();
        let advancing = dark && day.studying(Tech::FeudalAge);
        let stranded = dark && count >= 14 && !day.ready(Tech::FeudalAge);
        if advancing || !dark || stranded {
            if day.total(B::Barracks) == 0 {
                let plot = Plot {
                    kind: B::Barracks,
                    at: home,
                    radius: 20,
                    hands: 3,
                };
                self.build(turn, plot, villagers, busy);
            }
            self.gold_line(turn, eco, &day.town, busy);
        }

        // A full larder and Barracks that all work: the next Barracks is an army, the next field is
        // not. With 1,100 gold a minute and 2,000 food idle we once had three of them, for the
        // fields took each plank.
        if state.wall
            && day.stock.food > 700
            && day.stock.gold > 60
            && day.total(B::Barracks) < (count / 9).clamp(3, 24)
            && buildings
                .iter()
                .filter(|b| b.kind() == B::Barracks && !b.complete())
                .count()
                <= count / 90
            && !self.rests(buildings, B::Barracks)
        {
            let plot = Plot {
                kind: B::Barracks,
                at: home,
                radius: 36,
                hands: 4,
            };
            self.build(turn, plot, villagers, busy);
        }
        advancing
    }

    /// Two farms come before the first Range, five before the second, ten before the rest.
    /// Returns the farms that stand or are building and how many come first.
    pub(super) fn fields(
        &mut self,
        turn: &mut Turn<'_>,
        day: &Day<'_>,
        state: &State,
        busy: &mut BTreeSet<EntityId>,
    ) -> (usize, usize) {
        let (home, count, soldiers) = (day.town.home, day.town.count, day.town.soldiers);
        let (villagers, buildings) = (day.town.villagers, day.town.buildings);
        let (dark, stock) = (day.dark(), day.stock);
        let advancing = dark && day.studying(Tech::FeudalAge);
        let towns = day.total(B::TownCenter);
        let farms = day.total(B::Farm);
        self.farm_goal = if day.farmless {
            0
        } else {
            self.farms_wanted(turn, home, count, day.age, state.saving)
                .min(100)
        };
        let arming = (!dark || advancing) && day.total(B::ArcheryRange) < 2;
        let first_farms = match day.total(B::ArcheryRange) {
            0 if arming => 2,
            1 if arming && stock.food > 60 => 5,
            // Once the first siege and Stables stand, fields come before more schools: a school
            // without income stands idle.
            _ if day.castle()
                && soldiers >= 10
                && day.total(B::SiegeWorkshop) > 0
                && (!state.wall || day.total(B::Barracks) >= 3)
                && (towns >= 3 || stock.stone < 100) =>
            {
                (self.farm_goal * 3 / 4).max(10)
            }
            _ => 10,
        };
        if farms < self.farm_goal.min(first_farms) {
            self.farms(turn, home, villagers, buildings, busy);
        }
        if !dark {
            // The starting stone is the second town, not a tower.
            let spare = if towns < 3 {
                stock.stone.saturating_sub(100)
            } else {
                stock.stone
            };
            self.towers(turn, spare, villagers, buildings, busy);
        }
        (farms, first_farms)
    }

    /// Buildings. Each plan: what, how many of it near home, how far, how many builders.
    /// What is not to be had, or has no site, never stands in the way of the next.
    pub(super) fn plans(
        &mut self,
        turn: &mut Turn<'_>,
        day: &Day<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let (home, count, soldiers) = (day.town.home, day.town.count, day.town.soldiers);
        let (villagers, buildings) = (day.town.villagers, day.town.buildings);
        let (stock, castle) = (day.stock, day.castle());
        let nearby = |kind: B| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && near(b.center(), home, 48))
                .count()
        };
        let mut plans: Vec<(B, usize, i32, usize)> = Vec::new();
        if !day.dark() && day.done(B::Barracks) > 0 {
            plans.push((B::ArcheryRange, 1, 24, 4));
            if day.farmless {
                plans.push((B::Market, 1, 26, 3));
            }
            plans.push((B::ArcheryRange, 2, 24, 3));
            plans.push((B::Blacksmith, 1, 24, 2));
            // The storm: Archers without a pause from three Ranges, while the gold holds.
            if stock.gold > 250 && soldiers >= 4 && !castle {
                plans.push((B::ArcheryRange, 3, 24, 2));
            }
            plans.push((B::Market, 1, 26, 2));
            if !castle && count >= 34 && stock.wood >= 260 && stock.gold > 250 {
                plans.push((B::Barracks, 2, 24, 2));
            }
        }
        if castle {
            // Whatever lies about unused becomes schools, and the schools never rest.
            let spare = stock.food.min(stock.gold);
            let extra = if stock.wood > 400 {
                (spare / 1000).min(14) as usize
            } else {
                0
            };
            // Where one stands idle the next one is wood thrown away.
            let more = |kind: B, wanted: usize| {
                if self.rests(buildings, kind) {
                    wanted.min(3)
                } else {
                    wanted
                }
            };
            // Food is the glut of every big town, so Barracks may outnumber Ranges two to one.
            let hungry = if stock.food > 1200 && stock.wood > 400 {
                5
            } else {
                0
            };
            let barracks = more(B::Barracks, (count / 12).clamp(3, 20) + extra + hungry);
            let ranges = more(B::ArcheryRange, (count / 24).clamp(2, 9) + extra / 2);
            plans.push((B::Barracks, 2, 28, 3));
            if soldiers >= 10 {
                plans.push((B::SiegeWorkshop, 1, 28, 4));
            }
            plans.push((B::Barracks, 3, 28, 3));
            if count >= 80 {
                plans.push((B::University, 1, 30, 3));
            }
            plans.push((B::Barracks, barracks, 36, 3));
            plans.push((B::ArcheryRange, ranges, 36, 2));
            if count >= 90 {
                plans.push((B::SiegeWorkshop, 2, 30, 3));
                plans.push((B::Blacksmith, 2, 30, 2));
            }
            self.forts(turn, &day.town, spare > 1500, busy);
            self.develop(turn, home, villagers, buildings, busy);
        }
        for (kind, wanted, reach, hands) in plans {
            let blocked = self
                .no_site
                .get(&kind)
                .is_some_and(|until| *until > turn.now);
            if nearby(kind) >= wanted || !day.can(kind) || blocked {
                continue;
            }
            let plot = Plot {
                kind,
                at: home,
                radius: reach,
                hands,
            };
            self.build(turn, plot, villagers, busy);
            break;
        }
    }
}

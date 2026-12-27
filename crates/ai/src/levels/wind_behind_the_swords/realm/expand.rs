//! The last part of a realm decision: everything that is not owed.
use super::super::{Ai, Census, Turn, Works};
use super::{Dealing, Footing};
use aoe_sdk::{Age, BuildingKind as B, Economy, EntityId};
use std::collections::BTreeSet;

impl Ai {
    /// Houses, gold, every further building, the Market, the army and idle hands.
    pub(super) fn expand(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        footing: &Footing,
        sowing: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let Census {
            home,
            count,
            soldiers,
            villagers,
            buildings,
        } = census;
        let &Footing {
            saving,
            next_age,
            bare,
            emergency,
            threat,
            defend,
            steel,
            ..
        } = footing;
        let world = turn.world;
        let stock = eco.stockpile();
        let ore = eco.state.recent_deliveries[2] as usize;
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let farmless = !world
            .civilisation()
            .is_none_or(|c| c.building_available(B::Farm));
        let total = |kind: B| census.total(kind);
        let done = |kind: B| census.done(kind);
        let can = |kind: B| {
            world
                .civilisation()
                .is_none_or(|c| c.building_available(kind))
        };
        let towns = total(B::TownCenter);
        let farms = total(B::Farm);
        let barracks = total(B::Barracks);
        let ranges = total(B::ArcheryRange);
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count();

        let makers = done(B::Barracks) + ranges + done(B::SiegeWorkshop) + done(B::TownCenter);
        let margin = 3 + 2 * makers as u32;
        if eco.free_population() + 5 * (open_house as u32) < margin && open_house < 4 + barracks / 5
        {
            self.build(
                turn,
                Works {
                    kind: B::House,
                    at: home,
                    radius: 20,
                    hands: 1,
                },
                villagers,
                busy,
            );
        }

        // --- The first men of the army.
        let first =
            !dark && !defend && (soldiers < if count >= 24 { 12 } else { 8 } || threat || bare);
        if first {
            self.train(turn, eco, buildings, soldiers, count, emergency);
        }
        if !steel && (soldiers >= 3 || count >= 24) {
            self.study(turn, eco, buildings, count, soldiers);
        }
        if castle && !emergency {
            self.gold_line(turn, stock.gold, ore, census, busy);
        }

        // --- Everything else: what, how many in all, how many builders.
        let mut plans: Vec<(B, usize, usize)> = Vec::new();
        if castle {
            let rich = stock.food > 1200 && stock.wood > 400;
            let idle_schools = self.rests(buildings, B::Barracks);
            let schools = (count / 9).clamp(3, 24) + if rich { 6 } else { 0 };
            if soldiers >= 10 {
                plans.push((B::SiegeWorkshop, 1, 4));
            }
            if barracks >= 5 && !self.rests(buildings, B::ArcheryRange) {
                plans.push((B::ArcheryRange, (count / 32).clamp(1, 7), 3));
            }
            if !idle_schools || barracks < 4 {
                plans.push((B::Barracks, schools, 3));
            }
            if count >= 90 {
                plans.push((B::Stable, 3, 3));
            }
            if count >= 80 {
                plans.push((B::SiegeWorkshop, 2, 3));
                plans.push((B::Blacksmith, 2, 2));
            }
            if count >= 43 && total(B::Castle) < towns && can(B::Castle) && stock.stone < 700 {
                self.quarry(turn, home, villagers, buildings, busy);
            }
            self.forts(turn, home, count, villagers, buildings, busy);
        } else if !dark && count >= 34 && stock.wood >= 260 {
            plans.push((B::Barracks, 4, 2));
        }
        for (kind, wanted, hands) in plans {
            let blocked = self
                .no_site
                .get(&kind)
                .is_some_and(|until| *until > turn.now);
            if total(kind) >= wanted || !can(kind) || blocked {
                continue;
            }
            let at = if kind == B::Barracks {
                self.gate(home)
            } else {
                home
            };
            self.build(
                turn,
                Works {
                    kind,
                    at,
                    radius: 30,
                    hands,
                },
                villagers,
                busy,
            );
            break;
        }
        if castle {
            self.develop(turn, home, villagers, buildings, busy);
        }
        if !sowing && farms < self.farm_goal {
            self.field(turn, home, villagers, buildings, busy);
        }

        let dealing = Dealing {
            saving,
            farmless,
            towns,
            forting: castle && count >= 80,
        };
        self.trade(turn, eco, buildings, dealing);
        // With the first men on duty the food for the Castle Age is not for more of them, or its
        // price never comes near and nobody ever saves for it.
        let hold = age == Age::Feudal
            && next_age.is_some()
            && !emergency
            && stock.food < 900
            && soldiers * 2 >= count;
        if !defend && !first && !hold {
            self.train(turn, eco, buildings, soldiers, count, emergency);
        }
        if stock.food < 500 && !farmless {
            self.reap(turn, villagers, buildings, busy);
        }
        self.leash(turn, home, villagers, buildings, busy);
        self.crews(turn, eco, villagers, buildings, busy);
        self.hands(turn, home, villagers, buildings, dark, busy);
    }
}

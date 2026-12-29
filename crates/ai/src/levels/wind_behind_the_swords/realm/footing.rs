//! The first part of a realm decision: the age, the alarm and the army.
use super::super::{Ai, Ask, Census, Turn, around, dangerous, near};
use super::{CASTLE_AT, FEUDAL_AT, Footing};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, Tech, TileCoord,
};
use std::collections::BTreeSet;

impl Ai {
    /// The next age, the Stewards, the colonies and what an army at the gate asks for.
    pub(super) fn war_footing(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) -> Footing {
        let Census {
            home,
            count,
            soldiers,
            villagers,
            buildings,
        } = census;
        let world = turn.world;
        let stock = eco.stockpile();
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);

        // --- The next age, saved for only when it is near.
        let hard_pressed = self.worker_losses.len() >= 6
            || self.war.alarm_now(turn.now, turn.hz) > 0.6 * soldiers as f64;
        let next_age = match age {
            Age::Dark if count >= FEUDAL_AT || (self.boxed && stock.food >= 550) => {
                Some((Tech::FeudalAge, 2.5))
            }
            Age::Feudal if count >= CASTLE_AT || (count >= 20 && stock.food >= 650) => {
                Some((Tech::CastleAge, if count >= 40 { 3.5 } else { 2.2 }))
            }
            // Gold for this age is put into a purse, and the food is not left to the recruits.
            Age::Castle if count >= 68 && soldiers >= 24 && !hard_pressed => {
                Some((Tech::ImperialAge, 2.5))
            }
            _ => None,
        }
        .filter(|(t, _)| {
            census.ready(*t) && !census.studying(*t) && !self.bad_techs.contains_key(&(*t as u8))
        });
        let saving = next_age.is_some_and(|(tech, reach)| {
            let price = turn.tech_cost(tech);
            self.start.save_for(price, eco, reach, turn.now, turn.hz)
        });
        // A rich town with a small army is a gift to its neighbours.
        let bare = castle && count >= 60 && soldiers * 5 < count * 2 && soldiers < 140;
        // An army owed by the census gets food before another field, camp or Villager. A young
        // Castle town still doubles every ten minutes: there one man for five is enough while
        // nobody comes.
        let calm = castle
            && count < 80
            && !self.start.under_threat(turn.now, turn.hz)
            && self.worker_losses.is_empty();
        let owed_men = if calm { count / 5 } else { count / 3 };
        let army_owed = !dark && soldiers < owed_men && soldiers < 120;
        if self.due("slots", turn.now, 10 * turn.hz) {
            let camps: Vec<TileCoord> = buildings
                .iter()
                .filter(|b| b.complete() && matches!(b.kind(), B::MiningCamp | B::TownCenter))
                .map(Building::center)
                .collect();
            // Round every camp and town, the colonies too.
            let mut tiles = BTreeSet::new();
            for c in camps {
                let nodes = world.resources_in(Some(R::Gold), around(c, 9));
                tiles.extend(nodes.iter().filter(|n| near(c, n.tile, 9)).map(|n| n.id));
            }
            self.gold_room = 5 * tiles.len();
        }
        self.stewards(turn, eco, census, saving, bare);
        if castle {
            self.settle(turn, eco, census, busy);
            self.vanguard(turn, soldiers, villagers, buildings, busy);
        }

        let emergency =
            self.home_hit > 0 && turn.now < self.home_hit + 25 * turn.hz && soldiers < 24;
        let alarm = world
            .visible_enemies()
            .iter()
            .filter(|e| dangerous(world, e) && near(e.tile(), home, 36))
            .take(24)
            .count();
        // An army bigger than ours was seen: soldiers before everything that can wait.
        let threat = self.foe_strength(None) > 0.9 * soldiers as f64 && soldiers < 40;
        let defend = !dark && (emergency || soldiers < alarm.min(20));
        // An age that is near is paid before the recruits, and so is the steel: behind them the
        // stores were always empty, and mail and iron came twenty minutes after the first swords.
        let mut clicked = false;
        self.purse = 0;
        if saving
            && !defend
            && let Some((tech, _)) = next_age
        {
            let cost = turn.tech_cost(tech);
            let yard = buildings.iter().find(|b| {
                b.kind() == B::TownCenter && b.complete() && b.state.production_queue.is_empty()
            });
            if let Some(town) = yard
                && stock.food >= cost.food
                && turn.bank.gold >= cost.gold
            {
                let order = Order::Research {
                    building: town.id(),
                    tech,
                };
                self.send(turn, order, Ask::Study(tech));
                clicked = true;
            } else {
                self.purse = cost.gold;
            }
            turn.save(cost);
        }
        if !dark && !defend {
            self.learn_trades(turn, eco, buildings, !saving && !army_owed);
        }
        let steel = castle && !defend && soldiers >= 8;
        if steel {
            self.study(turn, eco, buildings, count, soldiers);
        }
        if castle && !defend && soldiers >= 20 && eco.free_population() >= 6 {
            self.open_forts(turn, eco, buildings, soldiers);
        }
        if defend {
            self.train(turn, eco, buildings, soldiers, count, true);
        } else if army_owed {
            self.train(turn, eco, buildings, soldiers, count, emergency);
        }

        Footing {
            saving,
            next_age,
            bare,
            army_owed,
            emergency,
            alarm,
            threat,
            defend,
            clicked,
            steel,
        }
    }
}

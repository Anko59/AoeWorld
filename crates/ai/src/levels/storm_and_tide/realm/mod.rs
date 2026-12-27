//! The realm's plan: Stewards, ages, buildings, research, training and the Market. Archers cost
//! no food, so all food becomes Villagers and ages, and the first wood after the Barracks becomes
//! Ranges. A town with too few soldiers trains before it builds: nobody may live beside us in
//! peace and nobody may walk in.
mod arms;
mod needs;
mod people;
mod sites;
mod stewards;
mod study;
mod trade;
mod train;
mod works;

use super::{Ai, Turn, Village};
use aoe_sdk::{Age, BuildingKind as B, Economy, EntityId, Tech, UnitKind as U, World, rules};
use std::collections::BTreeSet;

const FEUDAL_AT: usize = 18;
const CASTLE_AT: usize = 30;

/// Every Town Center feeds Villagers for itself, without an end.
fn crowd(towns: usize) -> usize {
    (190 + 40 * towns.saturating_sub(3)).min(460)
}

/// What the plans of one decision share.
struct State {
    count: usize,
    soldiers: usize,
    /// An age is being saved for, and its price is near.
    saving: bool,
    raided: bool,
    /// Swords from many Barracks stand in front of the bows.
    wall: bool,
    /// Rich, and hardly guarded.
    bare: bool,
}

/// The town as the decision found it, before any order.
struct Day<'a> {
    town: Village<'a>,
    world: &'a World,
    age: Age,
    stock: aoe_sdk::Stockpile,
    raided: bool,
    farmless: bool,
    /// Food and wood delivered lately.
    fed: usize,
    hewn: usize,
}

impl Day<'_> {
    fn dark(&self) -> bool {
        self.age == Age::Dark
    }

    fn castle(&self) -> bool {
        matches!(self.age, Age::Castle | Age::Imperial)
    }

    fn total(&self, kind: B) -> usize {
        self.town
            .buildings
            .iter()
            .filter(|b| b.kind() == kind)
            .count()
    }

    fn done(&self, kind: B) -> usize {
        self.town
            .buildings
            .iter()
            .filter(|b| b.kind() == kind && b.complete())
            .count()
    }

    fn can(&self, kind: B) -> bool {
        self.world
            .civilisation()
            .is_none_or(|c| c.building_available(kind))
    }

    fn studying(&self, tech: Tech) -> bool {
        self.town
            .buildings
            .iter()
            .any(|b| b.state.queued_technologies().any(|t| t == tech))
    }

    /// Whether the buildings an age asks for stand.
    fn ready(&self, tech: Tech) -> bool {
        rules::technologies()
            .iter()
            .find(|row| row.tech == tech)
            .is_some_and(|row| {
                row.building_kinds
                    .iter()
                    .filter(|k| self.done(**k) > 0)
                    .count()
                    >= row.building_count
            })
    }

    fn open_houses(&self) -> usize {
        self.town
            .buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count()
    }
}

impl Ai {
    pub(in crate::levels::storm_and_tide) fn run_realm(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
    ) {
        let world = turn.world;
        let Some(home) = self.home else { return };
        let buildings = world.my_buildings(None);
        let villagers = world.my_units(Some(U::Villager));
        let hidden = buildings
            .iter()
            .flat_map(|b| b.garrison())
            .filter(|g| g.kind == U::Villager)
            .count();
        let count = villagers.len() + hidden;
        let soldiers = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && Some(u.id()) != self.war.spy && u.kind() != U::Scout)
            .count();
        let age = eco.age();
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let stock = eco.stockpile();
        let raided = self.home_hit > 0 && turn.now < self.home_hit + 20 * turn.hz;
        let farmless = world
            .civilisation()
            .is_some_and(|c| !c.building_available(B::Farm));
        // Bows until the Castle Age: they eat only upkeep, so the food becomes Villagers. Then
        // swords in front of them. Gold is capped by its tiles for everybody and a swordsman takes
        // 20 of it: both arms together turn every kind of income into soldiers.
        let wall = castle
            && world
                .civilisation()
                .is_none_or(|c| c.building_available(B::Barracks));
        // A hungry army strikes at half speed and nobody new is trained: its bread is not for
        // sale.
        turn.bank.food = turn
            .bank
            .food
            .saturating_sub((soldiers as u32 * 2).min(300));
        // Who was sent somewhere a moment ago gets there, whatever else comes up.
        let mut busy: BTreeSet<EntityId> = self.jobs.keys().copied().collect();
        // A larder kept empty by training is healthy; only no deliveries at all are a famine.
        let fed = eco.state.recent_deliveries[0] as usize;
        let hewn = eco.state.recent_deliveries[1] as usize;
        if fed >= 20 || stock.food >= 120 || world.seconds() < 150 {
            self.fed_at = turn.now;
        }
        self.starving = turn.now > self.fed_at + 20 * turn.hz;
        // Farms, Houses and reseeds eat each plank, and the 100 for a camp never come together.
        self.woodless =
            count >= 14 && world.seconds() > 480 && stock.wood < 130 && hewn < count * 3 / 2;
        self.ledger(turn, eco, count, &buildings);

        self.refuge(turn, &villagers, &buildings, &mut busy);
        self.beasts(turn, home, &villagers, &mut busy);

        let day = Day {
            town: Village {
                home,
                count,
                soldiers,
                villagers: &villagers,
                buildings: &buildings,
            },
            world,
            age,
            stock,
            raided,
            farmless,
            fed,
            hewn,
        };
        let next_age = self.next_age(&day);
        let saving = self.saves(turn, eco, &day, next_age);
        let state = State {
            count,
            soldiers,
            saving,
            raided,
            wall,
            // A rich town with a small army is a gift to its neighbours.
            bare: castle && count >= 50 && soldiers * 5 < count * 2,
        };

        self.stewards(turn, eco, &buildings, &state);
        if castle {
            self.settle(turn, eco, &day.town, &mut busy);
            self.vanguard(turn, soldiers, &villagers, &buildings, &mut busy);
        }
        // The army eats the gold of the Imperial Age for ever unless that gold is put aside; food
        // and wood go on into Villagers, pikes and Skirmishers.
        if next_age == Some(Tech::ImperialAge) && !saving && !raided && soldiers >= 50 {
            let gold = turn.tech_cost(Tech::ImperialAge).gold;
            turn.bank.gold = turn.bank.gold.saturating_sub(gold);
        }
        self.villagers(turn, eco, &buildings, &state, next_age);

        self.necessities(turn, eco, &day, &mut busy);
        self.second_town(turn, eco, &day, &mut busy);
        self.feudal_second(turn, &day, &mut busy);
        self.coast(turn, &day.town, &state, day.dark(), &mut busy);

        let first = self.soldiers_first(turn, eco, &day, &state);
        self.roofs(turn, eco, &day, &mut busy);
        self.mill(turn, &day, &mut busy);
        let advancing = self.schools(turn, eco, &day, &state, &mut busy);
        let (farms, first_farms) = self.fields(turn, &day, &state, &mut busy);
        self.plans(turn, &day, &mut busy);
        if farms >= first_farms && farms < self.farm_goal {
            self.farms(turn, home, &villagers, &buildings, &mut busy);
        }

        self.trade(turn, eco, &buildings, &state, &day);
        if !first {
            self.study(turn, eco, &buildings, &state);
            self.train(turn, eco, &buildings, &state);
        }
        self.reap(turn, stock, &villagers, &buildings, &mut busy);
        self.miners(turn, eco, &day.town, advancing, &mut busy);
        self.hands(turn, home, &villagers, &buildings, day.dark(), &mut busy);
    }
}

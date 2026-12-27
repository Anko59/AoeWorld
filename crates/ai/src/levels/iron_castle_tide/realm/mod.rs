//! The realm: Stewards, Town Centers, ages, buildings, research and the training of the tide.
//! Barracks, Blacksmith and Market carry the town to the Castle Age; wood goes into Barracks.
mod defences;
mod expand;
mod stewards;
mod study;
mod sustain;
mod trade;
mod train;

use super::{Ai, Ask, Turn, Village, around, dangerous, near, table};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, Tech, TileCoord,
    Unit, UnitKind as U,
};
use std::collections::BTreeSet;

const FEUDAL_AT: usize = 18;
const CASTLE_AT: usize = 26;

/// Every Town Center feeds Villagers for itself, without an end.
fn crowd(towns: usize) -> usize {
    (200 + 60 * towns.saturating_sub(3)).min(440)
}

/// Research in the order it is wanted: fewest Villagers, fewest soldiers, and whether its price is
/// put aside when it cannot be paid at once.
const STUDIES: [(Tech, usize, usize, bool); 36] = [
    (Tech::ManAtArms, 0, 3, true),
    (Tech::HorseCollar, 22, 0, false),
    (Tech::DoubleBitAxe, 19, 0, false),
    (Tech::LongSwordsman, 0, 8, true),
    (Tech::Wheelbarrow, 32, 4, false),
    (Tech::ScaleMailArmor, 24, 8, false),
    (Tech::Forging, 26, 8, false),
    (Tech::GoldMining, 34, 0, true),
    (Tech::BowSaw, 40, 6, true),
    (Tech::HeavyPlow, 42, 8, true),
    (Tech::TwoHandedSwordsman, 0, 15, true),
    (Tech::Champion, 0, 30, true),
    (Tech::Arson, 34, 14, false),
    (Tech::ChainMailArmor, 40, 16, true),
    (Tech::Squires, 40, 16, false),
    // Outriders are the smaller part of the army: their steel waits for that of the swords.
    (Tech::LightCavalry, 90, 60, false),
    (Tech::Bloodlines, 100, 70, false),
    (Tech::Hussar, 140, 100, false),
    (Tech::IronCasting, 45, 20, true),
    (Tech::Gambesons, 45, 20, false),
    (Tech::HandCart, 60, 14, false),
    (Tech::Pikeman, 45, 25, false),
    (Tech::PlateMailArmor, 0, 40, true),
    (Tech::BlastFurnace, 0, 40, true),
    (Tech::GoldShaftMining, 70, 20, false),
    (Tech::CappedRam, 60, 40, false),
    (Tech::CropRotation, 70, 20, false),
    (Tech::TwoManSaw, 80, 20, false),
    (Tech::Conscription, 100, 60, false),
    (Tech::Halberdier, 100, 80, false),
    (Tech::SiegeRam, 100, 80, false),
    (Tech::Masonry, 120, 80, false),
    (Tech::Fletching, 90, 60, false),
    (Tech::BodkinArrow, 110, 80, false),
    (Tech::Guilds, 120, 80, false),
    (Tech::Hoardings, 150, 120, false),
];
/// What the first part of a realm decision finds, for the later parts.
struct Stage<'a> {
    eco: &'a Economy,
    home: TileCoord,
    count: usize,
    soldiers: usize,
    villagers: &'a [Unit],
    buildings: &'a [Building],
    /// Food, wood and gold delivered in the last minute.
    fed: usize,
    logs: usize,
    ore: usize,
    /// An age is being studied.
    ageing: bool,
    /// The town saves for an age.
    saving: bool,
    next_age_near: bool,
    bare: bool,
    army_owed: bool,
    alarm: usize,
    emergency: bool,
    threat: bool,
    defend: bool,
    clicked: bool,
    steel: bool,
}

/// What the Stewards are told about the town.
struct Census {
    saving: bool,
    count: usize,
    soldiers: usize,
    bare: bool,
}

/// What the Market trade depends on.
struct Needs {
    saving: bool,
    farmless: bool,
    towns: usize,
    forting: bool,
}

impl Ai {
    pub(super) fn run_realm(&mut self, turn: &mut Turn<'_>, eco: &Economy) {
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
        // Only the scout himself is no soldier: some peoples start with a man of the same kind as
        // their foot.
        self.men = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && u.kind() != U::Scout && Some(u.id()) != self.war.spy)
            .map(Unit::kind)
            .collect();
        let soldiers = self.men.len();
        self.plots = buildings.iter().map(Building::footprint).collect();
        let studying = |tech: Tech| {
            buildings
                .iter()
                .any(|b| b.state.queued_technologies().any(|t| t == tech))
        };
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let total = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let done = |kind: B| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && b.complete())
                .count()
        };
        let can = |kind: B| {
            world
                .civilisation()
                .is_none_or(|c| c.building_available(kind))
        };
        let stock = eco.stockpile();
        let farmless = !can(B::Farm);
        let mut busy: BTreeSet<EntityId> = BTreeSet::new();

        // --- The pulse: what really arrived in the last minute.
        let [fed, logs, ore] = [0, 1, 2].map(|i| eco.state.recent_deliveries[i] as usize);
        let clock = world.seconds();
        self.starving = clock > 170 && stock.food < 120 && fed < 8 + count;
        self.lean = clock > 150 && stock.food < 150 && fed < count * 14;
        self.woodless = count >= 14 && clock > 480 && stock.wood < 130 && logs * 2 < count * 3;
        // On a treeless plain the Market comes before everything.
        self.tight =
            can(B::Market) && total(B::Market) == 0 && clock > 240 && self.start.wood < 1300;
        if castle && count >= 45 && self.due("timber", turn.now, 40 * turn.hz) {
            self.timber = self.has_forest(turn, home, count, &buildings);
        }
        self.dry = done(B::Market) > 0
            && self.start.wood < 700
            && logs < count * 2
            && !(castle && count >= 45 && self.timber);
        // A hungry army strikes at half speed and nobody new is trained.
        turn.bank.food = turn
            .bank
            .food
            .saturating_sub((soldiers as u32 * 2).min(300));

        let ageing = studying(Tech::FeudalAge) || studying(Tech::CastleAge);
        self.survey(turn, home, count, ageing);
        self.shelter(turn, home, &buildings);
        self.refuge(turn, home, &villagers, &buildings, &mut busy);
        self.wildlife_guard(turn, &villagers, &mut busy);
        // The first hundred stone is the second Town Center's: before it stands a tower is only for
        // a town that is really bleeding.
        let two = total(B::TownCenter) >= 2 || eco.age() == Age::Imperial;
        if !dark && (two || self.worker_losses.len() >= 4 || stock.stone >= 325) {
            self.towers(turn, home, stock.stone, &villagers, &buildings, &mut busy);
        }
        // An ordinary start goes straight to the Castle Age; the odd ones have their own cures.
        if !castle && !self.tight && !self.dry && !farmless && !self.boxed && clock < 2700 {
            self.run_boom(
                turn,
                eco,
                &Village {
                    home,
                    count,
                    soldiers,
                    villagers: &villagers,
                    buildings: &buildings,
                },
                &mut busy,
            );
            return;
        }

        // --- The next age, saved for only when it is near.
        let ready = |tech: Tech| {
            table()
                .iter()
                .find(|row| row.tech == tech)
                .is_some_and(|row| {
                    row.building_kinds.iter().filter(|k| done(**k) > 0).count()
                        >= row.building_count
                })
        };
        let hard_pressed = self.worker_losses.len() >= 6
            || self.war.alarm_now(turn.now, turn.hz) > 0.6 * soldiers as f64;
        let next_age = match age {
            Age::Dark if count >= FEUDAL_AT || (self.boxed && stock.food >= 550) => {
                Some((Tech::FeudalAge, 2.5))
            }
            Age::Feudal if count >= CASTLE_AT || (count >= 20 && stock.food >= 650) => {
                Some((Tech::CastleAge, if count >= 40 { 3.5 } else { 2.2 }))
            }
            // The Imperial Age waits for an army that is not hard pressed.
            Age::Castle if count >= 68 && soldiers >= 24 && !hard_pressed => {
                Some((Tech::ImperialAge, 2.5))
            }
            _ => None,
        }
        .filter(|(t, _)| ready(*t) && !studying(*t) && !self.bad_techs.contains_key(&(*t as u8)));
        let saving = next_age.is_some_and(|(tech, reach)| {
            let price = turn.tech_cost(tech);
            self.start.save_for(price, eco, reach, turn.now, turn.hz)
        });
        // A rich town with a small army is a gift to its neighbours.
        let bare = castle && count >= 60 && soldiers * 5 < count * 2 && soldiers < 140;
        // An army owed by the census gets food before another field, camp or Villager.
        // A young Castle town still doubles quickly: there one man for five is enough
        // while nobody comes.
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
        self.stewards(
            turn,
            eco,
            &buildings,
            Census {
                saving,
                count,
                soldiers,
                bare,
            },
        );
        if castle {
            self.settle(
                turn,
                eco,
                &Village {
                    home,
                    count,
                    soldiers,
                    villagers: &villagers,
                    buildings: &buildings,
                },
                &mut busy,
            );
            self.vanguard(turn, soldiers, &villagers, &buildings, &mut busy);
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
        // An age that is near is paid before the recruits, and so is the steel.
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
        let steel = castle && !defend && soldiers >= 8;
        if steel {
            self.study(turn, eco, &buildings, count, soldiers);
        }
        if defend {
            self.train(turn, eco, &buildings, soldiers, count, true);
        } else if army_owed {
            self.train(turn, eco, &buildings, soldiers, count, emergency);
        }

        let stage = Stage {
            eco,
            home,
            count,
            soldiers,
            villagers: &villagers,
            buildings: &buildings,
            fed,
            logs,
            ore,
            ageing,
            saving,
            next_age_near: next_age.is_some(),
            bare,
            army_owed,
            alarm,
            emergency,
            threat,
            defend,
            clicked,
            steel,
        };
        let sowing = self.sustain(turn, &stage, &mut busy);
        self.expand(turn, &stage, sowing, &mut busy);
    }
}

//! The next age, then Villagers without a pause.
use super::super::{Ai, Ask, Turn};
use super::Town;
use aoe_sdk::{Age, BuildingKind, Economy, Order, Tech, UnitKind, rules};

const FEUDAL_AT: usize = 19;
const CASTLE_AT: usize = 24;

impl Ai {
    /// Seats the Stewards, trades, studies the next age and trains Villagers. Returns whether
    /// the town saves for an age, and whether the Feudal Age's buildings stand.
    pub(super) fn grow(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        town: &Town<'_>,
    ) -> (bool, bool) {
        let world = turn.world;
        let buildings = town.buildings;
        let (count, soldiers) = (town.count, town.soldiers);
        let (dark, castle) = (town.dark, town.castle);
        let table = world.civilisation().map_or_else(
            || {
                self.table
                    .get_or_insert_with(rules::technologies)
                    .as_slice()
            },
            |c| c.technologies(),
        );
        let ready = |tech: Tech| {
            table
                .iter()
                .find(|row| row.tech == tech)
                .is_some_and(|row| {
                    row.building_kinds
                        .iter()
                        .filter(|k| town.done(**k) > 0)
                        .count()
                        >= row.building_count
                })
        };
        let feudal_ready = ready(Tech::FeudalAge);
        let has_loom = table.iter().any(|r| r.tech == Tech::Loom);
        let next_age = match eco.age() {
            Age::Dark if count >= FEUDAL_AT || (count >= 8 && turn.bank.food >= 630) => {
                Some(Tech::FeudalAge)
            }
            Age::Feudal
                if town.secure
                    && (count >= CASTLE_AT || (count >= 14 && turn.bank.food >= 800)) =>
            {
                Some(Tech::CastleAge)
            }
            Age::Castle if count >= 65 && soldiers >= 28 => Some(Tech::ImperialAge),
            _ => None,
        }
        .filter(|tech| {
            ready(*tech) && !town.studying(*tech) && !self.bad_techs.contains_key(&(*tech as u8))
        });
        let saving = next_age.is_some();
        self.steward(turn, eco, buildings, town.advancing, saving, count);
        if !dark {
            self.trade(turn, eco, buildings, saving);
        }

        let queued: usize = buildings
            .iter()
            .map(|b| {
                b.state
                    .queued_units()
                    .filter(|k| *k == UnitKind::Villager)
                    .count()
            })
            .sum();
        // The town never stops growing.
        let grown = town.total(BuildingKind::TownCenter);
        let cap = match eco.age() {
            Age::Dark => FEUDAL_AT + 5,
            Age::Feudal => 40,
            _ => (150 + 30 * grown.saturating_sub(2)).min(230),
        };
        let mut wanted = cap.saturating_sub(count + queued);
        let mut aged = false;
        let mut room = eco.free_population() as usize;
        for center in buildings
            .iter()
            .filter(|b| b.kind() == BuildingKind::TownCenter && b.complete())
        {
            let queue = center.state.production_queue.len();
            if dark
                && (6..FEUDAL_AT).contains(&count)
                && queue == 0
                && !eco.has_researched(Tech::Loom)
                && !self.bad_techs.contains_key(&(Tech::Loom as u8))
                && has_loom
                && turn.pay(turn.tech_cost(Tech::Loom))
            {
                let order = Order::Research {
                    building: center.id(),
                    tech: Tech::Loom,
                };
                self.send(turn, order, Ask::Study(Tech::Loom));
                continue;
            }
            if let Some(tech) = next_age
                && !aged
            {
                aged = true;
                let cost = turn.tech_cost(tech);
                if queue == 0 && turn.pay(cost) {
                    let order = Order::Research {
                        building: center.id(),
                        tech,
                    };
                    self.send(turn, order, Ask::Study(tech));
                    continue;
                }
                // While the price is far off, another Villager pays for itself.
                let far = turn.bank.food * 2 < cost.food && count < CASTLE_AT + 6;
                if !far {
                    turn.save(cost);
                    continue;
                }
            }
            let fund_defence = castle
                && town.riders
                && town.alarm >= 3
                && soldiers < town.alarm + 8
                && town.done(BuildingKind::Stable) > 0
                && turn.bank.gold >= 80;
            if queue < 1 + usize::from(turn.bank.food > 150 && !saving)
                && (!fund_defence || turn.bank.food >= 125)
                && wanted > 0
                && room > 0
                && turn.pay(turn.unit_cost(UnitKind::Villager))
            {
                wanted -= 1;
                room -= 1;
                let order = Order::Train {
                    building: center.id(),
                    kind: UnitKind::Villager,
                };
                self.send(turn, order, Ask::Other);
            }
        }
        (saving, feudal_ready)
    }
}

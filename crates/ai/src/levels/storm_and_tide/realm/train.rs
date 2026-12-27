//! Which soldiers the schools train.
use super::super::war::trains;
use super::super::{Ai, Ask, Known, Turn};
use super::State;
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, Tech, TileCoord, Unit,
    UnitKind as U, distance_squared, rules,
};

impl Ai {
    pub(super) fn train(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        state: &State,
    ) {
        let State {
            count,
            soldiers,
            raided,
            wall,
            saving,
            ..
        } = *state;
        let world = turn.world;
        let known: Vec<Tech> = eco.researched().collect();
        let options = |building: B| match world.civilisation() {
            Some(c) => c.training_options(building, eco.age(), &known),
            None => rules::training_options(building, eco.age(), &known),
        };
        let pick = |building: B, line: U| {
            let options = options(building);
            let found = options
                .iter()
                .find(|k| rules::unit_profile(**k).line == line);
            // Some civilisations break walls with something else than rams.
            let other = || {
                options.iter().find(|k| {
                    let p = rules::unit_profile(**k);
                    line == U::BatteringRam && p.siege && p.range <= 2
                })
            };
            found.or_else(other).copied()
        };
        // Some peoples have their own foot instead of swordsmen.
        let sword = pick(B::Barracks, U::Militia).or_else(|| {
            options(B::Barracks).into_iter().find(|k| {
                let p = rules::unit_profile(*k);
                p.armed && !p.siege && !p.naval && p.range < 3 && p.line != U::Spearman
            })
        });
        // Who stands in the queues counts too: twenty Barracks would all answer the same riders.
        let kinds: Vec<U> = world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military())
            .map(Unit::kind)
            .chain(buildings.iter().flat_map(|b| b.state.queued_units()))
            .collect();
        let (mut spears, mut swords, mut bows, mut skirms, mut rams) = (0, 0, 0, 0, 0);
        for kind in kinds {
            let p = self.profile(kind);
            if p.siege {
                rams += 1;
            } else if p.line == U::Spearman {
                spears += 1;
            } else if p.line == U::Skirmisher {
                skirms += 1;
            } else if p.ranged {
                bows += 1;
            } else if kind != U::Villager && kind != U::Steward && !p.rider && !p.naval {
                swords += 1;
            }
        }
        let foe_riders = self.riders_seen();
        let bowmen = self.bows_seen();
        // A thin screen always; pikes against riders, for no horse of ours meets them.
        let screen = if soldiers >= 8 {
            (soldiers / 9).min(8)
        } else {
            0
        };
        let against = if wall {
            (foe_riders * 4 / 5).min(soldiers / 2 + 4)
        } else {
            foe_riders + 2 * usize::from(foe_riders > 1)
        };
        let spears_wanted = screen.max(against).min(160);
        // In the Feudal Age the food is for the next age; a few swords hold the wood line.
        let swords_wanted = if wall {
            usize::MAX
        } else if raided || (!saving && turn.bank.food > 900) {
            12
        } else {
            3
        };
        // Who is trained next to the enemy fights five minutes earlier.
        let field = self.known.values().filter(|k| trains(k.kind));
        let field: Vec<TileCoord> = field.map(Known::center).collect();
        let mut makers: Vec<(usize, usize, i64, EntityId, &Building)> = buildings
            .iter()
            .filter(|b| {
                b.complete() && matches!(b.kind(), B::Barracks | B::ArcheryRange | B::SiegeWorkshop)
            })
            .map(|b| {
                let rank = match b.kind() {
                    // Spearmen before Archers while more riders were seen than we have spears.
                    B::Barracks if foe_riders >= 2 && spears < spears_wanted => 0,
                    B::SiegeWorkshop => 0,
                    // Five swords stand before two bows: they take less of the gold and none of
                    // the wood, and those two are always short. Whoever is rarer goes first.
                    B::Barracks if wall && swords * 2 < bows * 5 => 1,
                    B::ArcheryRange => 2,
                    _ => 3,
                };
                let road = field
                    .iter()
                    .map(|f| distance_squared(*f, b.center()))
                    .min()
                    .unwrap_or(0);
                (rank, b.state.production_queue.len(), road, b.id(), b)
            })
            .collect();
        makers.sort_by_key(|m| (m.0, m.1, m.2, m.3));
        // Whoever stops at a number dies beside full stores.
        let flush = turn.bank.food > 1500 && turn.bank.gold > 1000;
        let limit = match eco.age() {
            Age::Dark => 4,
            Age::Feudal => 16 + count * 3 / 4,
            _ if flush => 1400,
            _ => (20 + count * 5 / 2).min(800),
        };
        let deep = match turn.bank.food {
            2001.. => 5,
            901.. => 3,
            _ => 2,
        };
        let crowded = soldiers >= limit || (eco.state.food_upkeep_shortage && soldiers > 30);
        // Three rams for each host.
        let rams_wanted = if soldiers >= 50 { 7 + soldiers / 45 } else { 4 };
        let spear = pick(B::Barracks, U::Spearman);
        let mut held = false;
        for (_, queue, _, _, b) in makers {
            #[allow(clippy::if_same_then_else)] // each case has its own reason, in order
            let kind = match b.kind() {
                B::SiegeWorkshop if rams < rams_wanted && queue == 0 && soldiers >= 8 => {
                    pick(B::SiegeWorkshop, U::BatteringRam)
                }
                _ if queue >= deep => None,
                B::ArcheryRange if !crowded || (raided && soldiers < limit + 10) => {
                    let broke = turn.bank.gold < 45 && (skirms * 3 < soldiers || soldiers < 12);
                    // Skirmishers cost no gold and win against bows, whatever else we train.
                    if (skirms < bowmen.min(soldiers / if wall { 5 } else { 3 }) || broke)
                        && turn.bank.food > 100
                        && turn.bank.wood > 60
                    {
                        pick(B::ArcheryRange, U::Skirmisher)
                    } else {
                        pick(B::ArcheryRange, U::Archer)
                            .or_else(|| pick(B::ArcheryRange, U::Skirmisher))
                    }
                }
                B::Barracks if eco.age() == Age::Dark => {
                    if raided && soldiers < 4 {
                        sword
                    } else {
                        None
                    }
                }
                B::Barracks if !crowded || (foe_riders >= 2 && spears < spears_wanted) => {
                    let paid = |k: &U| turn.has(turn.unit_cost(*k));
                    // Without gold the wall is made of spears.
                    let planks = if turn.bank.food > 900 { 60 } else { 220 };
                    let mass = turn.bank.wood > planks
                        && turn.bank.food > 250
                        && wall
                        && spears * 2 < soldiers + 6;
                    if spears < spears_wanted && spear.is_some() {
                        spear
                    } else if swords < swords_wanted && sword.as_ref().is_some_and(paid) {
                        sword
                    } else if mass || (raided && soldiers < 12) {
                        spear
                    } else if wall {
                        sword
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(kind) = kind else { continue };
            // A second unit in the queue only when money lies about.
            let ranged = b.kind() == B::ArcheryRange;
            if queue > 0 && (turn.bank.food < 250 || (turn.bank.gold < 250 && ranged)) {
                continue;
            }
            let cost = turn.unit_cost(kind);
            if turn.pay(cost) {
                spears += usize::from(Some(kind) == spear);
                swords += usize::from(Some(kind) == sword);
                rams += usize::from(b.kind() == B::SiegeWorkshop);
                skirms += usize::from(ranged && cost.gold == 0);
                let order = Order::Train {
                    building: b.id(),
                    kind,
                };
                self.send(turn, order, Ask::Other);
            } else if (b.kind() == B::SiegeWorkshop && rams < 4) || (ranged && !held) {
                // The price of the next one is not for whoever comes after him in the list.
                held = true;
                turn.save(cost);
            }
        }
    }
}

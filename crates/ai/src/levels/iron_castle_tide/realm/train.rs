//! Training the tide: swords, spears, outriders and rams.
use super::super::{Ai, Ask, Turn};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, Order, Tech, UnitKind as U, distance_squared, rules,
};

impl Ai {
    /// Swords for food and a little gold; spears against riders, and whenever the gold is out;
    /// a few rams to open the Castles.
    pub(in crate::levels::iron_castle_tide) fn train(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        soldiers: usize,
        count: usize,
        raided: bool,
    ) {
        let world = turn.world;
        let known: Vec<Tech> = eco.researched().collect();
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        let options = |building: B| match world.civilisation() {
            Some(c) => c.training_options(building, eco.age(), &known),
            None => rules::training_options(building, eco.age(), &known),
        };
        let foot = options(B::Barracks);
        let of = |line: U| {
            foot.iter()
                .find(|k| rules::unit_profile(**k).line == line)
                .copied()
        };
        let spear = of(U::Spearman);
        // Some peoples have their own foot instead of swordsmen.
        let sword = of(U::Militia).or_else(|| {
            foot.iter()
                .find(|k| {
                    let p = rules::unit_profile(**k);
                    p.armed && !p.siege && !p.naval && p.line != U::Spearman
                })
                .copied()
        });
        // Food-only outriders turn a glut of food into army when both gold and timber
        // are exhausted. They fight beside the tide; they do not replace its swords.
        let horse = options(B::Stable).into_iter().find(|k| {
            let cost = rules::unit_cost(*k);
            cost.food > 0
                && cost.wood == 0
                && cost.gold == 0
                && rules::unit_counter_bonus(U::Spearman, *k) > 5
        });
        let ram = {
            let siege = options(B::SiegeWorkshop);
            siege
                .iter()
                .find(|k| rules::unit_profile(**k).line == U::BatteringRam)
                .or_else(|| siege.iter().find(|k| rules::unit_profile(**k).range <= 2))
                .copied()
        };
        self.war.ramless = castle && ram.is_none();
        let (mut spears, mut rams, mut horses) = (0, 0, 0);
        for k in self
            .men
            .clone()
            .into_iter()
            .chain(buildings.iter().flat_map(|b| b.state.queued_units()))
        {
            let p = self.profile(k);
            spears += usize::from(p.line == U::Spearman);
            rams += usize::from(p.siege);
            horses += usize::from(
                p.rider && rules::unit_cost(k).wood == 0 && rules::unit_cost(k).gold == 0,
            );
        }
        let (foe_riders, _, _) = self.foes_seen();
        let spears_wanted = if castle {
            (foe_riders * 4 / 5).min(soldiers / 2 + 4)
        } else {
            foe_riders + usize::from(foe_riders > 0) * 2
        }
        .min(160);
        let menace = self.start.under_threat(turn.now, turn.hz);
        let limit = match eco.age() {
            Age::Dark => 4,
            Age::Feudal if raided || menace => 14 + count,
            Age::Feudal => 12 + count / 2,
            // No ceiling beside full stores.
            _ if turn.bank.food > 1200 => 1500,
            _ => (30 + count * 3).min(900),
        };
        let crowded = soldiers >= limit || (eco.state.food_upkeep_shortage && soldiers > 30);
        let rams_wanted = (soldiers / 20 + 2).min(16);
        let mut makers: Vec<&Building> = buildings
            .iter()
            .filter(|b| {
                b.complete() && matches!(b.kind(), B::Barracks | B::Stable | B::SiegeWorkshop)
            })
            .collect();
        // The Barracks nearest to the war fill first; food-only horse use what is left.
        let front = self.war.spearhead(20);
        makers.sort_by_key(|b| {
            let far = front.map_or(0, |f| distance_squared(b.center(), f));
            // Swords eat first: outriders take what is left.
            let rank = match b.kind() {
                B::Barracks => 0,
                B::SiegeWorkshop => 1,
                _ => 2,
            };
            (rank, b.state.production_queue.len(), far, b.id())
        });
        for b in makers {
            let queue = b.state.production_queue.len();
            if b.kind() == B::Stable {
                let Some(kind) = horse else { continue };
                if crowded
                    || queue >= 2
                    || horses * 3 >= soldiers + 8
                    || turn.bank.food < if turn.bank.gold < 60 { 200 } else { 700 }
                {
                    continue;
                }
                let price = turn.unit_cost(kind);
                if turn.pay(price) {
                    horses += 1;
                    self.send(
                        turn,
                        Order::Train {
                            building: b.id(),
                            kind,
                        },
                        Ask::Other("outrider"),
                    );
                }
                continue;
            }
            if b.kind() == B::SiegeWorkshop {
                let Some(kind) = ram else { continue };
                if rams >= rams_wanted || queue > 0 || soldiers < 14 {
                    continue;
                }
                let price = turn.unit_cost(kind);
                if turn.pay(price) {
                    rams += 1;
                    self.send(
                        turn,
                        Order::Train {
                            building: b.id(),
                            kind,
                        },
                        Ask::Other("ram"),
                    );
                } else if rams < 3 && soldiers >= 22 && !raided {
                    // Without rams no host leaves.
                    turn.save(price);
                }
                continue;
            }
            let deep = match turn.bank.food {
                2001.. => 5,
                901.. => 3,
                _ => 2,
            };
            if crowded || queue >= deep {
                continue;
            }
            if eco.age() == Age::Dark && !(raided && soldiers < 4) {
                continue;
            }
            // A second man in the queue only when money lies about.
            if queue > 0 && turn.bank.food < 250 {
                continue;
            }
            // Upgrades wait for no queue: one Barracks keeps its yard free for the next one.
            let affordable =
                |kind: Option<U>, turn: &Turn<'_>| kind.filter(|k| turn.has(turn.unit_cost(*k)));
            let kind = if spears < spears_wanted && spear.is_some() {
                affordable(spear, turn)
            } else {
                affordable(sword, turn).or_else(|| {
                    // Without gold the tide is made of spears.
                    let mass = (turn.bank.wood >= 25 && turn.bank.gold < 100)
                        || (turn.bank.wood > 220 && spears * 2 < soldiers + 6);
                    affordable(spear, turn).filter(|_| mass || (raided && soldiers < 12))
                })
            };
            let Some(kind) = kind else { continue };
            if turn.pay(turn.unit_cost(kind)) {
                spears += usize::from(Some(kind) == spear);
                self.send(
                    turn,
                    Order::Train {
                        building: b.id(),
                        kind,
                    },
                    Ask::Other("soldier"),
                );
            }
        }
    }
}

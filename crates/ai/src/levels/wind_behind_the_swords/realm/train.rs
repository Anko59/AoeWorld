//! The training of the army.
use super::super::{Ai, Ask, Turn};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, Order, Tech, UnitKind as U, distance_squared, rules,
};

impl Ai {
    /// Swords for food and a little gold in front; spears against riders, and whenever the gold is
    /// out; a wing of bows behind them; a few rams to open the forts.
    pub fn train(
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
        // are exhausted. They fight beside the swords; they do not replace them.
        let horse = options(B::Stable).into_iter().find(|k| {
            let cost = rules::unit_cost(*k);
            cost.food > 0
                && cost.wood == 0
                && cost.gold == 0
                && rules::unit_counter_bonus(U::Spearman, *k) > 5
        });
        // None before the Castle Age: that gold is the age's.
        let range = if castle {
            options(B::ArcheryRange)
        } else {
            Vec::new()
        };
        let shot = |line: U| {
            range
                .iter()
                .find(|k| rules::unit_profile(**k).line == line)
                .copied()
        };
        let horseman = shot(U::CavalryArcher);
        let bow = shot(U::Archer).or(horseman);
        let javelin = shot(U::Skirmisher);
        let ram = self.ram_kind(turn, eco);
        self.war.ramless = castle && ram.is_none();
        let (mut spears, mut rams, mut horses, mut bows, mut javelins, mut feet) =
            (0, 0, 0, 0, 0, 0);
        for k in self
            .men
            .clone()
            .into_iter()
            .chain(buildings.iter().flat_map(|b| b.state.queued_units()))
        {
            let p = self.profile(k);
            spears += usize::from(p.line == U::Spearman);
            rams += usize::from(p.siege);
            let shoots = p.ranged && !p.siege && !p.naval;
            bows += usize::from(shoots);
            feet += usize::from(shoots && !p.rider && p.line != U::Skirmisher);
            javelins += usize::from(p.line == U::Skirmisher);
            horses += usize::from(
                p.rider && rules::unit_cost(k).wood == 0 && rules::unit_cost(k).gold == 0,
            );
        }
        let (foe_riders, foe_bows, foe_blades) = self.foes_seen();
        let spears_wanted = if castle {
            (foe_riders * 4 / 5).min(soldiers / 2 + 4)
        } else {
            foe_riders + usize::from(foe_riders > 0) * 2
        }
        .min(160);
        // How many of a hundred men shoot: many against foot, few against lancers.
        let foes = foe_riders + foe_bows + foe_blades;
        let wing = if foe_riders * 2 > foes && foes >= 8 {
            18
        } else if foe_blades * 2 > foes && foes >= 8 {
            38
        } else {
            30
        };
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
                b.complete()
                    && matches!(
                        b.kind(),
                        B::Barracks | B::Stable | B::SiegeWorkshop | B::ArcheryRange
                    )
            })
            .collect();
        // The school nearest to the war fills first; food-only horse use what is left.
        let front = self.war.spearhead(20);
        makers.sort_by_key(|b| {
            let far = front.map_or(0, |f| distance_squared(b.center(), f));
            // Outriders came first here once and ate the food of the swords.
            let rank = match b.kind() {
                B::ArcheryRange if bows * 100 < soldiers * wing / 2 => 0,
                B::Barracks => 1,
                B::ArcheryRange => 2,
                B::SiegeWorkshop => 3,
                _ => 4,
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
            if b.kind() == B::ArcheryRange {
                let deep = if turn.bank.gold > 900 { 3 } else { 1 };
                // Gold that no sword can use, because the larder is empty, becomes bows.
                let glut = turn.bank.gold > 700 && turn.bank.wood > 300;
                if crowded
                    || queue >= deep
                    || soldiers < 12
                    || (bows * 100 >= (soldiers + 6) * if glut { 45 } else { wing })
                {
                    continue;
                }
                let bowed = foe_bows * 5 > foes * 2 && foe_bows >= 8;
                let spare = turn.bank.wood > 90 && turn.bank.food > 200;
                #[allow(clippy::if_same_then_else)] // two reasons for javelins
                let kind = if spare && bowed && javelins * 4 < soldiers {
                    javelin
                } else if spare && turn.bank.gold < 60 && javelins * 7 < soldiers {
                    javelin
                } else if feet >= 16 && turn.bank.gold > 350 && foe_bows * 3 < foes {
                    horseman.or(bow)
                } else {
                    bow
                };
                let Some(kind) = kind else { continue };
                if turn.pay(turn.unit_cost(kind)) {
                    bows += 1;
                    javelins += usize::from(Some(kind) == javelin);
                    self.send(
                        turn,
                        Order::Train {
                            building: b.id(),
                            kind,
                        },
                        Ask::Other("bow"),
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
                    // Without rams no host leaves: 480 swords once died under towers and forts.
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
                    // Without gold the front is made of spears.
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

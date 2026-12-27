//! The middle of a boom decision: houses, camps, the coast and the schools.
use super::super::{Ai, Census, Turn, Works, around, near, table};
use super::Busy;
use aoe_sdk::{Age, BuildingKind as B, Economy, ResourceKind as R, Tech, distance_squared};

impl Ai {
    /// What the town cannot live without, the first fields and what the ages ask for.
    pub(super) fn boom_needs(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        to_feudal: bool,
        to_castle: bool,
        busy: &mut Busy,
    ) {
        let Census {
            home,
            count,
            soldiers,
            villagers,
            buildings,
        } = census;
        let world = turn.world;
        let clock = world.seconds();
        let stock = eco.stockpile();
        let [fed, logs] = [0, 1].map(|i| eco.state.recent_deliveries[i] as usize);
        let dark = eco.age() == Age::Dark;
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
        let ready = |tech: Tech| {
            table()
                .iter()
                .find(|row| row.tech == tech)
                .is_some_and(|row| {
                    row.building_kinds.iter().filter(|k| done(**k) > 0).count()
                        >= row.building_count
                })
        };

        // --- What the town cannot live without.
        self.finish_foundations(turn, villagers, buildings, busy);
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count();
        let full = eco.free_population() == 0 && open_house == 0;
        let makers = done(B::TownCenter) + usize::from(!dark) * done(B::Barracks).min(2);
        if eco.free_population() + 5 * (open_house as u32) < 2 + 2 * makers as u32 && open_house < 2
        {
            self.build(
                turn,
                Works {
                    kind: B::House,
                    at: home,
                    radius: 20,
                    hands: if full { 2 } else { 1 },
                },
                villagers,
                busy,
            );
        }
        if !full || clock < 200 || stock.wood < 40 {
            self.boxed_since = turn.now;
        }
        self.boxed = turn.now > self.boxed_since + 45 * turn.hz;
        let weak_wood = logs < 70.max(count * 3) && stock.wood < 175;
        if total(B::LumberCamp) == 0 {
            if let Some(tree) = world.nearest_resource(R::Wood, home) {
                let hands = if count < 6 { 1 } else { 2 };
                self.build(
                    turn,
                    Works {
                        kind: B::LumberCamp,
                        at: tree.tile,
                        radius: 6,
                        hands,
                    },
                    villagers,
                    busy,
                );
            }
        } else if weak_wood
            && count >= 14
            && done(B::Mill) > 0
            && total(B::LumberCamp) == done(B::LumberCamp)
            && total(B::LumberCamp) < 2 + count / 9
        {
            if self.due("near wood", turn.now, 20 * turn.hz) {
                self.grove = self.near_grove(turn, home, buildings);
            }
            if let Some(at) = self.grove
                && self.build(
                    turn,
                    Works {
                        kind: B::LumberCamp,
                        at,
                        radius: 5,
                        hands: 3,
                    },
                    villagers,
                    busy,
                )
            {
                self.grove = None;
            }
        }
        if (count >= 8 || (count >= 6 && stock.food < 60)) && total(B::Mill) == 0 {
            let at = world
                .resources_in(Some(R::Food), around(home, 16))
                .into_iter()
                .filter(|n| !world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id))
                .map_or(home, |n| n.tile);
            self.build(
                turn,
                Works {
                    kind: B::Mill,
                    at,
                    radius: 8,
                    hands: 1,
                },
                villagers,
                busy,
            );
        }
        self.coast(turn, home, fed, villagers, buildings, busy);
        if self.starving && fed == 0 {
            self.rescue(turn, villagers, busy);
        }
        self.break_out(turn, eco, villagers, buildings, busy);

        // --- Fields that keep the Town Center busy come before the first school.
        let farms = total(B::Farm);
        let hungry = stock.food < 155 && fed < (count * 8).max(85);
        let established = done(B::Market) > 0 && done(B::Blacksmith) > 0;
        let seed = if dark || !established {
            count / 4
        } else {
            count * 2 / 5
        };
        if hungry && count >= 9 && done(B::Mill) > 0 && farms < seed && farms < done(B::Farm) + 2 {
            self.field(turn, home, villagers, buildings, busy);
        }

        // --- What the ages ask for.
        let stranded = dark && count >= 14 && !ready(Tech::FeudalAge);
        let market_first = !dark && weak_wood && stock.gold >= 250;
        if market_first && done(B::Mill) > 0 && total(B::Market) == 0 {
            self.build(
                turn,
                Works {
                    kind: B::Market,
                    at: home,
                    radius: 24,
                    hands: 3,
                },
                villagers,
                busy,
            );
        }
        if to_feudal || !dark || stranded {
            if total(B::Barracks) == 0 {
                self.build(
                    turn,
                    Works {
                        kind: B::Barracks,
                        at: self.gate(home),
                        radius: 22,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            if total(B::MiningCamp) == 0
                && let Some(gold) = self.near_gold(turn, home)
                && near(gold.tile, home, 45)
            {
                self.build(
                    turn,
                    Works {
                        kind: B::MiningCamp,
                        at: gold.tile,
                        radius: 5,
                        hands: 2,
                    },
                    villagers,
                    busy,
                );
            }
        }
        if !dark {
            if can(B::Blacksmith) && total(B::Blacksmith) == 0 {
                self.build(
                    turn,
                    Works {
                        kind: B::Blacksmith,
                        at: home,
                        radius: 24,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            if can(B::Market) && done(B::Mill) > 0 && total(B::Market) == 0 {
                self.build(
                    turn,
                    Works {
                        kind: B::Market,
                        at: home,
                        radius: 24,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            // A people without a Smith or a Market needs another Feudal building.
            if !(can(B::Blacksmith) && can(B::Market)) {
                for kind in [B::ArcheryRange, B::Stable] {
                    if can(kind) && total(kind) == 0 && !ready(Tech::CastleAge) {
                        self.build(
                            turn,
                            Works {
                                kind,
                                at: home,
                                radius: 24,
                                hands: 3,
                            },
                            villagers,
                            busy,
                        );
                        break;
                    }
                }
            }
        }

        // --- The Castle Age is paid: its Barracks and the timber of the second town.
        if to_castle {
            if total(B::Barracks) < 2 {
                self.build(
                    turn,
                    Works {
                        kind: B::Barracks,
                        at: self.gate(home),
                        radius: 25,
                        hands: 3,
                    },
                    villagers,
                    busy,
                );
            }
            if soldiers >= 6 {
                turn.save(turn.building_cost(B::TownCenter));
            }
        }
    }
}

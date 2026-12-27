//! The daily needs of the town: Villagers, foundations, food, wood, Houses and fields.
use super::super::{Ai, Ask, Plot, Turn, Village, around};
use super::{FEUDAL_AT, Stage, crowd};
use aoe_sdk::{
    Age, BuildingKind as B, EntityId, Order, ResourceKind as R, Tech, Unit, UnitKind as U,
    distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// Villagers, foundations, food, wood, Houses and fields. Returns whether it sows.
    pub(super) fn sustain(
        &mut self,
        turn: &mut Turn<'_>,
        &Stage {
            eco,
            home,
            count,
            soldiers,
            villagers,
            buildings,
            fed,
            logs,
            ageing,
            saving,
            bare,
            army_owed,
            alarm,
            defend,
            clicked,
            ..
        }: &Stage<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) -> bool {
        let world = turn.world;
        let age = eco.age();
        let dark = age == Age::Dark;
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let stock = eco.stockpile();
        let clock = world.seconds();
        let farmless = world
            .civilisation()
            .is_some_and(|c| !c.building_available(B::Farm));
        let studying = |tech: Tech| {
            buildings
                .iter()
                .any(|b| b.state.queued_technologies().any(|t| t == tech))
        };
        let total = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let done = |kind: B| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && b.complete())
                .count()
        };

        // --- Villagers without a pause.
        let queued: usize = buildings
            .iter()
            .map(|b| b.state.queued_units().filter(|k| *k == U::Villager).count())
            .sum();
        // Where every fourth Villager finds no work the next one is a swordsman.
        let jobless = villagers.iter().filter(|v| v.idle()).count();
        let cap = match age {
            _ if castle && count >= 45 && jobless * 4 > count => 0,
            Age::Dark => FEUDAL_AT + 6,
            Age::Feudal => 60,
            _ => crowd(done(B::TownCenter)),
        };
        let mut aged = false;
        for (at, town) in buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .enumerate()
        {
            let queue = town.state.production_queue.len();
            if dark
                && (10..FEUDAL_AT).contains(&count)
                && queue <= 1
                && !eco.has_researched(Tech::Loom)
                && !studying(Tech::Loom)
                && !self.bad_techs.contains_key(&(Tech::Loom as u8))
                && !self.lacks(turn, Tech::Loom)
                && turn.bank.food >= 100
                && turn.pay(turn.tech_cost(Tech::Loom))
            {
                let order = Order::Research {
                    building: town.id(),
                    tech: Tech::Loom,
                };
                self.send(turn, order, Ask::Study(Tech::Loom));
                continue;
            }
            // One Town Center keeps its yard free for the click.
            if saving && !defend && !aged {
                aged = true;
                if clicked || turn.bank.food < 50 || queue > 0 || castle {
                    continue;
                }
            }
            if (bare && at > 0 && (alarm >= 5 || turn.bank.food < 130))
                || (army_owed && stock.food < 260)
            {
                continue;
            }
            if queue < 1 + usize::from(turn.bank.food > 200)
                && count + queued < cap
                && turn.pay(turn.unit_cost(U::Villager))
            {
                let order = Order::Train {
                    building: town.id(),
                    kind: U::Villager,
                };
                self.send(turn, order, Ask::Other("villager"));
            }
        }

        // --- What the town cannot live without.
        self.finish_foundations(turn, villagers, buildings, busy);
        let towns = total(B::TownCenter);
        if towns == 0 {
            let at = villagers.first().map_or(home, Unit::tile);
            self.build(
                turn,
                Plot {
                    kind: B::TownCenter,
                    at,
                    radius: 30,
                    hands: 8,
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
        if total(B::LumberCamp) == 0
            && let Some(tree) = world.nearest_resource(R::Wood, home)
        {
            let hands = if count < 6 { 1 } else { 2 };
            self.build(
                turn,
                Plot {
                    kind: B::LumberCamp,
                    at: tree.tile,
                    radius: 6,
                    hands,
                },
                villagers,
                busy,
            );
        }
        if self.tight && done(B::Mill) > 0 && (count >= 15 || !dark) {
            if dark {
                let cost = turn.building_cost(B::Market);
                turn.save(cost);
            } else {
                self.build(
                    turn,
                    Plot {
                        kind: B::Market,
                        at: home,
                        radius: 24,
                        hands: 4,
                    },
                    villagers,
                    busy,
                );
            }
        }
        // Wood comes before the Houses.
        if (done(B::Mill) > 0 || !dark) && !(self.tight && total(B::LumberCamp) >= 2) && !self.dry {
            self.wood_line(
                turn,
                logs,
                stock.wood,
                &Village {
                    home,
                    count,
                    soldiers,
                    villagers,
                    buildings,
                },
                busy,
            );
        }
        let open_house = buildings
            .iter()
            .filter(|b| b.kind() == B::House && !b.complete())
            .count();
        let full = eco.free_population() == 0 && open_house == 0;
        if full {
            self.build(
                turn,
                Plot {
                    kind: B::House,
                    at: home,
                    radius: 20,
                    hands: 2,
                },
                villagers,
                busy,
            );
        }
        if !full || clock < 200 || stock.wood < 40 || count > 60 {
            self.boxed_since = turn.now;
        }
        self.boxed = turn.now > self.boxed_since + 45 * turn.hz;
        if self.boxed {
            self.open_up(turn, home, villagers, buildings, busy);
        }
        // A Mill whose foundation nobody can walk to is none: the next one stands by the town.
        let again = done(B::Mill) == 0
            && self.starving
            && total(B::Mill) < 4
            && self.due("mill again", turn.now, 45 * turn.hz);
        if ((count >= 8 || (count >= 6 && stock.food < 60)) && total(B::Mill) == 0) || again {
            let at = world
                .resources_in(Some(R::Food), around(home, 16))
                .into_iter()
                .filter(|n| !self.starving && !world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id))
                .map_or(home, |n| n.tile);
            self.build(
                turn,
                Plot {
                    kind: B::Mill,
                    at,
                    radius: 8,
                    hands: 1,
                },
                villagers,
                busy,
            );
        }

        // --- Fields up to the floor of this stage.
        let farms = total(B::Farm);
        let barracks = total(B::Barracks);
        self.farm_goal = if farmless {
            0
        } else {
            self.farms_wanted(turn, home, count, age, saving || ageing)
        };
        #[allow(clippy::if_same_then_else)]
        let floor = if self.tight {
            2
        } else if dark {
            if self.lean { 5 } else { 3 }
        } else if barracks == 0 {
            2
        } else if total(B::Blacksmith) == 0 {
            6
        } else if total(B::Market) == 0 {
            9
        } else if !castle {
            18
        } else {
            // Fields for a new town, but never so many that no plank is left for a Barracks.
            (18 + 9 * towns.saturating_sub(1)).min(12 + 8 * barracks)
        };
        let sowing = farms < self.farm_goal.min(floor);
        if sowing {
            self.field(turn, home, villagers, buildings, busy);
        }
        sowing
    }
}

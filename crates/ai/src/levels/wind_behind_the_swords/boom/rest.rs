//! The end of a boom decision.
use super::super::{Ai, Census, Turn, around};
use super::{Busy, Leftover};
use aoe_sdk::{Age, BuildingKind as B, Economy, ResourceKind as R};

impl Ai {
    /// The end of a boom decision: fields, camps, studies, the first men and idle hands.
    pub(super) fn boom_rest(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        left: Leftover,
        busy: &mut Busy,
    ) {
        let Census {
            home,
            count,
            soldiers,
            villagers,
            buildings,
        } = census;
        let Leftover {
            saving,
            armed,
            to_castle,
        } = left;
        let world = turn.world;
        let stock = eco.stockpile();
        let [logs, ore] = [1, 2].map(|i| eco.state.recent_deliveries[i] as usize);
        let dark = eco.age() == Age::Dark;
        let total = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let done = |kind: B| {
            buildings
                .iter()
                .filter(|b| b.kind() == kind && b.complete())
                .count()
        };
        let farms = total(B::Farm);
        let established = done(B::Market) > 0 && done(B::Blacksmith) > 0;

        // --- Fields in step with the town.
        if done(B::Mill) > 0 && !dark {
            let berries: u32 = world
                .resources_in(Some(R::Food), around(home, 17))
                .iter()
                .filter(|n| !world.known_water(n.tile))
                .map(|n| u32::from(n.remaining))
                .sum();
            let share = if saving { 45 } else { 40 };
            let mut goal = (count * share / 100).saturating_sub((berries / 140) as usize);
            if stock.food > 600 && total(B::Market) == 0 {
                goal = 0;
            }
            self.farm_goal = goal;
            if farms < goal && farms < done(B::Farm) + 3 {
                self.field(turn, home, villagers, buildings, busy);
            }
        }
        if count >= 20 && self.due("new camps", turn.now, 24 * turn.hz) {
            self.near_camps(turn, eco, census, [logs, ore], busy);
        }

        // The axe and the collar that pay for themselves, from what the age leaves over.
        if !dark && established {
            self.learn_trades(turn, eco, buildings, !saving && !to_castle);
        }
        // While the Town Center studies, the whole harvest becomes the first men of the tide.
        if !armed || (to_castle && soldiers < 30) {
            self.train(turn, eco, buildings, soldiers, count, !armed);
        }

        if stock.food < 400 {
            self.reap(turn, villagers, buildings, busy);
        }
        self.leash(turn, home, villagers, buildings, busy);
        self.crews(turn, eco, villagers, buildings, busy);
        self.hands(turn, home, villagers, buildings, dark, busy);
    }
}

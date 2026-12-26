//! Building sites, their builders and the wood they need.
use super::super::{Ai, Ask, Plot, Turn};
use super::{Busy, beside, free_hand};
use aoe_sdk::{Building, BuildingKind as B, Order, TileCoord, Unit, distance_squared};
use std::collections::BTreeMap;

impl Ai {
    /// Somebody goes back to every foundation that made no progress for a while.
    pub(in crate::levels::iron_castle_tide) fn finish_foundations(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        if !self.due("foundations", turn.now, 12 * turn.hz) {
            return;
        }
        let mut progress = BTreeMap::new();
        for b in buildings
            .iter()
            .filter(|b| !b.complete() && b.kind() != B::FishTrap)
        {
            let at = b.state.progress_permille;
            progress.insert(b.id(), at);
            if self.progress.get(&b.id()) != Some(&at) {
                continue;
            }
            let hands = if matches!(b.kind(), B::TownCenter | B::Castle) {
                3
            } else {
                1
            };
            let mut builders = Vec::new();
            for _ in 0..hands {
                if let Some(v) = free_hand(villagers, b.center(), busy) {
                    busy.insert(v.id());
                    builders.push(v.id());
                }
            }
            if !builders.is_empty() {
                let order = Order::Construct {
                    builders,
                    building: b.id(),
                };
                self.send(turn, order, Ask::Other("construct"));
            }
        }
        self.progress = progress;
    }

    /// The nearest free site a Villager can walk to; mountains need a wide search.
    fn site(
        &mut self,
        turn: &Turn<'_>,
        kind: B,
        at: TileCoord,
        radius: i32,
        villagers: &[Unit],
    ) -> Option<TileCoord> {
        let world = turn.world;
        let layers = match kind {
            // A camp far from its trees, or a field far from its Mill, is worth nothing.
            B::LumberCamp | B::MiningCamp => [(radius, 0), (radius + 2, 0), (radius + 5, 0)],
            B::Farm if self.starving => [(radius, 0), (radius + 4, 0), (radius + 10, 0)],
            B::Farm => [(radius, 0), (radius + 1, 0), (radius + 3, 0)],
            B::Dock => [(radius, 0), (radius + 8, 0), (radius + 16, 0)],
            _ => [(radius, 1), (radius + 12, 0), (60, 0)],
        };
        let walker = villagers
            .iter()
            .min_by_key(|v| (distance_squared(v.tile(), at), v.id()))?
            .tile();
        let mut avoid: Vec<TileCoord> = self.bad_sites.iter().map(|(tile, _)| *tile).collect();
        // On a closed shelf the first places offered can lie behind a cliff: a small town tries
        // many places for its Houses.
        let tries = if kind == B::House && villagers.len() < 14 {
            24
        } else if self.boxed {
            12
        } else {
            4
        };
        for (reach, space) in layers {
            for _ in 0..tries {
                let Some(site) = world.find_build_site(kind, at, reach, space, &avoid) else {
                    break;
                };
                if !world.land_known(walker)
                    || beside(kind, site)
                        .iter()
                        .any(|t| world.land_reachable(walker, *t))
                {
                    return Some(site);
                }
                avoid.push(site);
                self.bad_sites.push((site, turn.now + 120 * turn.hz));
            }
        }
        None
    }

    /// The Steward prepays up to two Farm reseeds per Mill. Borrow only enough of that wood to
    /// place a critical foundation on this very turn.
    fn reclaim_wood(&mut self, turn: &mut Turn<'_>, needed: u32) {
        let amount = turn.building_cost(B::Farm).wood;
        if amount == 0 || turn.refunded || turn.sent >= 39 {
            return;
        }
        let count = needed.div_ceil(amount) as usize;
        let mills = turn.world.my_complete_buildings(Some(B::Mill));
        let refunds: Vec<_> = mills
            .iter()
            .flat_map(|m| std::iter::repeat_n(m.id(), usize::from(m.state.farm_reseeds)))
            .take(count)
            .collect();
        if refunds.len() < count {
            return;
        }
        for building in refunds {
            self.send(
                turn,
                Order::FarmReseed {
                    building,
                    add: false,
                },
                Ask::Other("refund"),
            );
            turn.bank.wood += amount;
        }
        turn.refunded = true;
    }

    /// Places a building near a tile, or saves for it.
    pub(in crate::levels::iron_castle_tide) fn build(
        &mut self,
        turn: &mut Turn<'_>,
        Plot {
            kind,
            at,
            radius,
            hands,
        }: Plot,
        villagers: &[Unit],
        busy: &mut Busy,
    ) -> bool {
        // What cannot be placed must not hold back the wood for everything else.
        if self
            .no_site
            .get(&kind)
            .is_some_and(|until| *until > turn.now)
            || turn
                .world
                .civilisation()
                .is_some_and(|c| !c.building_available(kind))
        {
            return false;
        }
        let cost = turn.building_cost(kind);
        let owed = self.start.owed.is_some_and(|(k, _)| k == kind) || kind == B::LumberCamp;
        if turn.bank.wood < cost.wood && owed {
            self.reclaim_wood(turn, cost.wood - turn.bank.wood);
        }
        if !turn.pay(cost) {
            turn.save(cost);
            return false;
        }
        // The verdict and the foundation arrive a decision later.
        self.no_site.insert(kind, turn.now + 3 * turn.hz);
        let Some(origin) = self.site(turn, kind, at, radius, villagers) else {
            self.no_site.insert(kind, turn.now + 10 * turn.hz);
            return false;
        };
        // Only hands that can walk there: a far colony's Villager stands for ever at a river.
        let world = turn.world;
        let sides = beside(kind, origin);
        let able: Vec<Unit> = villagers
            .iter()
            .filter(|v| {
                !world.land_known(v.tile())
                    || sides.iter().any(|t| world.land_reachable(v.tile(), *t))
            })
            .copied()
            .collect();
        let mut builders = Vec::new();
        for _ in 0..hands {
            if let Some(v) = free_hand(&able, origin, busy) {
                busy.insert(v.id());
                builders.push(v.id());
            }
        }
        if builders.is_empty() {
            return false;
        }
        let order = Order::Build {
            builders,
            kind,
            origin,
        };
        self.send(turn, order, Ask::Site(kind, origin));
        true
    }
}

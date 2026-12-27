//! Building sites, their builders and the wood they need.
use super::super::{Ai, Ask, Plot, Turn, near};
use super::free_hand;
use super::yard::Yard;
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, TileCoord, TileRect, Unit,
    distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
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
            B::LumberCamp | B::MiningCamp => [(radius, 0), (radius + 3, 0), (radius + 6, 0)],
            B::Farm if self.starving => [(radius, 0), (radius + 4, 0), (radius + 10, 0)],
            B::Farm => [(radius, 0), (radius + 1, 0), (radius + 3, 0)],
            B::Dock => [(radius, 0), (radius + 8, 0), (radius + 16, 0)],
            // A colony belongs where it was planned, or nobody finds its foundation again.
            B::TownCenter if radius <= 14 => [(radius, 1), (radius, 0), (radius + 8, 0)],
            _ => [(radius, 1), (radius + 12, 0), (60, 0)],
        };
        let walker = villagers
            .iter()
            .min_by_key(|v| (distance_squared(v.tile(), at), v.id()))?
            .tile();
        let mut avoid: Vec<TileCoord> = self.bad_sites.iter().map(|(tile, _)| *tile).collect();
        // On closed ground every place narrows some way: a narrow way is better than no House.
        let boxed = self.land.boxed > 0 && turn.now > self.land.boxed + 15 * turn.hz;
        let tries = match villagers.len() {
            0..=29 if boxed => 24,
            0..=29 => 12,
            _ => 5,
        };
        let solid = !matches!(kind, B::Farm | B::Dock) && !boxed;
        let walls: Vec<TileRect> = world
            .my_buildings(None)
            .iter()
            .filter(|b| !matches!(b.kind(), B::Farm | B::Road | B::Bridge) && !b.kind().is_gate())
            .map(Building::footprint)
            .collect();
        let mut yard: Option<(TileCoord, Yard)> = None;
        for (reach, space) in layers {
            for _ in 0..tries {
                let Some(site) = world.find_build_site(kind, at, reach, space, &avoid) else {
                    break;
                };
                let beside = [
                    TileCoord::new(site.x - 1, site.y),
                    TileCoord::new(site.x + kind.side(), site.y),
                    TileCoord::new(site.x, site.y - 1),
                    TileCoord::new(site.x, site.y + kind.depth()),
                ];
                if !world.land_known(walker)
                    || beside.iter().any(|t| world.land_reachable(walker, *t))
                {
                    if yard.as_ref().is_none_or(|(m, _)| !near(*m, site, 8)) {
                        yard = Some((site, Yard::new(world, site, &walls)));
                    }
                    let end = TileCoord::new(site.x + kind.side(), site.y + kind.depth());
                    let area = TileRect::new(site, end);
                    if yard
                        .as_mut()
                        .is_some_and(|(_, y)| y.allows(area, walker, solid))
                    {
                        return Some(site);
                    }
                }
                avoid.push(site);
                self.bad_sites.push((site, turn.now + 120 * turn.hz));
            }
        }
        None
    }

    /// Wood hardly comes in: which one building ends that, or arms the town at all? The Steward
    /// spends every plank on Houses for 30 and fields for 60, so the 100 for a camp or the 175 for
    /// a school never come together by themselves: one town of ours stood with 60 Villagers, 2,200
    /// gold and no Barracks until it was razed. What cannot be paid in time steps aside for a
    /// while.
    pub(in crate::levels::storm_and_tide) fn ledger(
        &mut self,
        turn: &Turn<'_>,
        eco: &Economy,
        count: usize,
        buildings: &[Building],
    ) {
        let now = turn.now;
        self.waived.retain(|_, until| *until > now);
        let total = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let hewn = eco.state.recent_deliveries[1] as usize;
        if count < 12 || turn.world.seconds() < 420 || hewn >= count * 2 {
            self.owed = None;
            return;
        }
        let (stock, dark) = (eco.stockpile(), eco.age() == Age::Dark);
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        let digging = buildings
            .iter()
            .any(|b| b.kind() == B::LumberCamp && !b.complete());
        let ladder = [
            (B::LumberCamp, self.land.grove.is_some() && !digging),
            // Gold that lies about becomes wood there.
            (
                B::Market,
                !dark && total(B::Market) == 0 && stock.gold > 350,
            ),
            (B::Barracks, !dark && total(B::Barracks) == 0),
            (
                B::TownCenter,
                castle && total(B::TownCenter) == 1 && stock.stone >= 100,
            ),
        ];
        let can = |kind| {
            turn.world
                .civilisation()
                .is_none_or(|c| c.building_available(kind))
        };
        let want = ladder
            .into_iter()
            .find(|(kind, missing)| *missing && can(*kind) && !self.waived.contains_key(kind));
        match (want, self.owed) {
            (None, _) => self.owed = None,
            (Some((kind, _)), Some((old, since))) if old == kind => {
                if now > since + 180 * turn.hz {
                    self.waived.insert(old, now + 60 * turn.hz);
                    self.owed = None;
                }
            }
            (Some((kind, _)), _) => self.owed = Some((kind, now)),
        }
    }

    /// Whether the wood for what is owed is still missing.
    pub(in crate::levels::storm_and_tide) fn debt(&self, turn: &Turn<'_>, eco: &Economy) -> bool {
        self.owed
            .is_some_and(|(kind, _)| eco.stockpile().wood < turn.building_cost(kind).wood)
    }

    /// The Steward prepays reseeds at the Mills. That wood comes back at once, enough of it to
    /// place what is owed in this very turn, or none.
    fn reclaim(&mut self, turn: &mut Turn<'_>, needed: u32) {
        let each = turn.building_cost(B::Farm).wood;
        if each == 0 || turn.sent > 36 {
            return;
        }
        let count = needed.div_ceil(each) as usize;
        let mills = turn.world.my_buildings(Some(B::Mill));
        let paid: Vec<EntityId> = mills
            .iter()
            .filter(|m| m.complete())
            .flat_map(|m| std::iter::repeat_n(m.id(), usize::from(m.state.farm_reseeds)))
            .take(count)
            .collect();
        if paid.len() < count {
            return;
        }
        for building in paid {
            let order = Order::FarmReseed {
                building,
                add: false,
            };
            self.send(turn, order, Ask::Other);
            turn.bank.wood += each;
        }
    }

    /// Places a building near a tile, or saves for it.
    pub(in crate::levels::storm_and_tide) fn build(
        &mut self,
        turn: &mut Turn<'_>,
        Plot {
            kind,
            at,
            radius,
            hands,
        }: Plot,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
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
        if turn.bank.wood < cost.wood && self.owed.is_some_and(|(k, _)| k == kind) {
            self.reclaim(turn, cost.wood - turn.bank.wood);
        }
        if !turn.pay(cost) {
            turn.save(cost);
            return false;
        }
        // The verdict and the foundation arrive a decision later.
        self.no_site.insert(kind, turn.now + 3 * turn.hz);
        let Some(origin) = self.site(turn, kind, at, radius, villagers) else {
            self.no_site.insert(kind, turn.now + 10 * turn.hz);
            if kind == B::House && self.land.boxed == 0 {
                self.land.boxed = turn.now;
            }
            return false;
        };
        if kind == B::House {
            self.land.boxed = 0;
        }
        let mut builders = Vec::new();
        for _ in 0..hands {
            if let Some(v) = free_hand(villagers, origin, busy) {
                busy.insert(v.id());
                self.jobs.insert(v.id(), turn.now + 20 * turn.hz);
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

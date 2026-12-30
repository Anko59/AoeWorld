//! What the land round home gives.
use super::super::{Ai, Turn, around, gap, near};
use aoe_sdk::{ResourceKind, TileCoord, distance_squared};

impl Ai {
    pub fn survey(&mut self, turn: &Turn<'_>, home: TileCoord, count: usize, ageing: bool) {
        if !self.due("land", turn.now, 15 * turn.hz) {
            return;
        }
        let world = turn.world;
        let seconds = world.seconds();
        let sum = |kind: ResourceKind, reach: i32| -> u32 {
            world
                .resources_in(Some(kind), around(home, reach))
                .iter()
                .filter(|n| near(n.tile, home, reach))
                .map(|n| u32::from(n.remaining))
                .sum()
        };
        self.start.wood = sum(ResourceKind::Wood, 24);
        self.start.gold = sum(ResourceKind::Gold, 36);
        let (mut all, mut good) = (0, 0);
        for dy in (-21..=21).step_by(3) {
            for dx in (-21..=21).step_by(3) {
                let at = TileCoord::new(home.x + dx, home.y + dy);
                let Some(free) = world.passable(at) else {
                    continue;
                };
                all += 1;
                good += u32::from(free);
            }
        }
        self.start.open = good * 100 / all.max(1);
        self.start.foe = self
            .known
            .values()
            .map(|k| gap(k.center(), home) as i32)
            .min();
        if (150..900).contains(&seconds) {
            let s = &self.start;
            self.start.poor |= (seconds >= 300 && s.wood < 2200)
                || s.gold < 1600
                || s.open < 60
                || s.foe.is_some_and(|d| d < 60);
        }
        let ledger = &mut self.start;
        if ageing {
            ledger.history.clear();
        }
        ledger.history.push_back((turn.now, count));
        while ledger
            .history
            .front()
            .is_some_and(|(at, _)| turn.now > at + 240 * turn.hz)
        {
            ledger.history.pop_front();
        }
        let then = ledger.history.front().map_or(count, |h| h.1);
        ledger.stalled =
            seconds > 780 && count < 90 && ledger.history.len() >= 14 && count < then + 5;
    }

    /// Food on land that somebody from home can really reach, and food in the water.
    pub fn wild_food(&mut self, turn: &Turn<'_>, home: TileCoord) -> (u32, u32) {
        if let Some((at, land, sea)) = self.wild
            && turn.now < at + 8 * turn.hz
        {
            return (land, sea);
        }
        let world = turn.world;
        let (mut land, mut sea) = (0, 0);
        for n in world.resources_in(Some(ResourceKind::Food), around(home, 32)) {
            if world.known_water(n.tile) {
                sea += u32::from(n.remaining);
            } else if near(n.tile, home, 18)
                && (!world.land_known(home)
                    || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| {
                        world.land_reachable(home, TileCoord::new(n.tile.x + d.0, n.tile.y + d.1))
                    }))
            {
                land += u32::from(n.remaining);
            }
        }
        for a in world.animals() {
            if near(a.position.tile_floor(), home, 14)
                && (a.kind.is_herdable() || (a.hp == 0 && a.kind.huntable()))
            {
                land += u32::from(a.food_remaining);
            }
        }
        self.wild = Some((turn.now, land, sea));
        (land, sea)
    }

    /// The nearest mine: the world searches every node it knows, so it is asked seldom.
    pub fn near_gold(&mut self, turn: &Turn<'_>, home: TileCoord) -> Option<aoe_sdk::ResourceNode> {
        if let Some((at, node)) = self.vein
            && turn.now < at + 20 * turn.hz
        {
            return node;
        }
        let node = turn
            .world
            .resources_in(Some(ResourceKind::Gold), around(home, 45))
            .into_iter()
            .min_by_key(|n| (distance_squared(n.tile, home), n.id));
        self.vein = Some((turn.now, node));
        node
    }
}

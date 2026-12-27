//! The storm: ten to thirty Feudal Archers with a few spears who take the nearest realm's income
//! away. They go from one place where his people work to the next, first the Lumber Camps, then
//! mines, Mills and the woods round the town, always outside his arrows. They shoot whoever is
//! there, leave when a bigger army comes, and come back at another place. The host with the rams
//! joins them.
mod run;

use super::war::harmless;
use super::{Ai, Turn, gap, near};
use aoe_sdk::{BuildingKind as B, EntityId, TileCoord, Unit, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

const FIRST: usize = 9;
const FULL: usize = 32;

/// An enemy soldier as he was last seen.
pub struct Foe {
    pub owner: u64,
    pub at: u64,
    pub worth: f64,
    pub kind: UnitKind,
    pub tile: TileCoord,
}

#[derive(Default)]
pub struct Pack {
    pub band: BTreeSet<EntityId>,
    /// The starved realm and the middle of its town.
    pub den: Option<(u64, TileCoord)>,
    /// Enemy Villagers seen lately: where, when and whose.
    pub prey: BTreeMap<EntityId, (TileCoord, u64, u64)>,
    /// Enemy soldiers seen lately.
    pub foes: BTreeMap<EntityId, Foe>,
    riders: BTreeMap<EntityId, (UnitKind, u64)>,
    pub rest_until: u64,
    flee_until: u64,
    launches: u32,
    /// Working places of the den, and when we last stood there.
    haunts: BTreeMap<TileCoord, u64>,
    haunt: Option<(TileCoord, u64)>,
    best: i64,
    since: u64,
}

impl Ai {
    pub(super) fn watch_prey(&mut self, turn: &Turn<'_>, soldiers: &[Unit], enemies: &[Unit]) {
        for e in enemies.iter().filter(|e| e.kind() == UnitKind::Villager) {
            let owner = self.owner_index(e.owner());
            self.dead.remove(&owner);
            self.pack.prey.insert(e.id(), (e.tile(), turn.now, owner));
        }
        // Every soldier seen is counted for four minutes, so that nobody marches into an army
        // that was in sight a moment ago.
        for e in enemies
            .iter()
            .filter(|e| e.is_military() && e.kind() != UnitKind::Scout)
        {
            let owner = self.owner_index(e.owner());
            let profile = self.profile(e.kind());
            let foe = Foe {
                owner,
                at: turn.now,
                worth: profile.worth,
                kind: e.kind(),
                tile: e.tile(),
            };
            self.dead.remove(&owner);
            self.pack.foes.insert(e.id(), foe);
            if profile.rider {
                self.pack.riders.insert(e.id(), (e.kind(), turn.now));
            }
        }
        let (now, hz) = (turn.now, turn.hz);
        let dead = &self.fallen;
        self.pack
            .foes
            .retain(|id, f| now < f.at + 240 * hz && !dead.contains(id));
        self.pack
            .riders
            .retain(|id, (_, at)| now < *at + 400 * hz && !dead.contains(id));
        self.pack.prey.retain(|id, (tile, at, _)| {
            now < *at + 240 * hz
                && !dead.contains(id)
                && (now < *at + 2 * hz || !soldiers.iter().any(|s| near(s.tile(), *tile, 4)))
        });
        self.fallen.clear();
    }

    /// Enemy bowmen on foot seen in the last minutes.
    pub(super) fn bows_seen(&mut self) -> usize {
        let kinds: Vec<UnitKind> = self.pack.foes.values().map(|f| f.kind).collect();
        kinds
            .into_iter()
            .filter(|k| {
                let p = self.profile(*k);
                p.ranged && !p.rider && !p.siege
            })
            .count()
    }

    /// Enemy riders seen in the last minutes, and one for each Stable we know of: Spearmen must
    /// stand before they come.
    pub(super) fn riders_seen(&mut self) -> usize {
        let stables = match self.home {
            Some(home) => self
                .known
                .values()
                .filter(|k| k.kind == B::Stable && near(k.center(), home, 130))
                .count(),
            None => 0,
        };
        self.pack.riders.len().max((2 * stables).min(6))
    }

    /// The army of one realm, or of the strongest one, as far as it was seen lately.
    pub(super) fn foe_strength(&self, owner: Option<u64>) -> f64 {
        let mut sums: BTreeMap<u64, f64> = BTreeMap::new();
        for f in self.pack.foes.values() {
            *sums.entry(f.owner).or_default() += f.worth;
        }
        match owner {
            Some(owner) => sums.get(&owner).copied().unwrap_or(0.0),
            None => sums.into_values().fold(0.0, f64::max),
        }
    }

    fn pick_den(&mut self, home: TileCoord) {
        if let Some((owner, at)) = self.pack.den
            && self
                .known
                .values()
                .any(|k| k.owner == owner && near(k.center(), at, 6))
        {
            return;
        }
        // A Town Center is where the Villagers are; any other house is second best.
        self.pack.den = self
            .known
            .iter()
            .filter(|(id, k)| !harmless(k.kind) && !self.bad_target(**id))
            .min_by_key(|(id, k)| {
                let town = i64::from(k.kind != B::TownCenter) * 60;
                let feared = i64::from(self.war.fears(k.owner)) * 200;
                (gap(k.center(), home) as i64 + town + feared, **id)
            })
            .map(|(_, k)| (k.owner, k.center()));
        self.pack.best = i64::MAX;
        self.pack.since = 0;
        self.pack.haunts.clear();
        self.pack.haunt = None;
    }

    /// Sends the band out, or more Archers after it. `reserve` stands at home.
    pub(super) fn muster(
        &mut self,
        turn: &Turn<'_>,
        home: TileCoord,
        reserve: &[Unit],
        danger: f64,
    ) {
        if danger > 1.0 || turn.now < self.pack.rest_until || !self.war.idle() {
            return;
        }
        let mut bows: Vec<EntityId> = Vec::new();
        let mut spears: Vec<EntityId> = Vec::new();
        for u in reserve.iter().filter(|u| u.health() > 0.6) {
            match self.profile(u.kind()).line {
                UnitKind::Archer => bows.push(u.id()),
                UnitKind::Spearman | UnitKind::Militia => spears.push(u.id()),
                _ => {}
            }
        }
        if self.pack.band.is_empty() {
            self.pick_den(home);
            let need = FIRST + 4 * self.pack.launches.min(4) as usize;
            let Some((owner, _)) = self.pack.den else {
                return;
            };
            // Against a bigger army the Archers stay together at home and grow.
            let safe = self.foe_strength(Some(owner)) * 1.1 < bows.len().min(FULL) as f64
                && self.foe_strength(None) < 1.3 * reserve.len() as f64;
            if safe && bows.len() >= need {
                self.pack.launches += 1;
                self.pack.best = i64::MAX;
                self.pack.since = 0;
                self.pack.band.extend(bows.into_iter().take(FULL));
                // The thin screen.
                let screen = if self.pack.riders.is_empty() { 4 } else { 10 };
                self.pack.band.extend(spears.into_iter().take(screen));
            }
        } else if self.pack.band.len() < FULL && bows.len() >= 9 {
            // Most of them go after the band in one body, some keep the gate.
            let go = bows.len() - 3;
            self.pack.band.extend(bows.into_iter().take(go.min(12)));
        }
    }

    fn disband(&mut self, turn: &Turn<'_>, rest: u64) {
        for id in &self.pack.band {
            self.war.forget(*id);
        }
        self.pack.band.clear();
        self.pack.den = None;
        self.pack.rest_until = turn.now + rest * turn.hz;
    }
}

//! The ledger of a start: what the land gives, whether the town still grows, and the one thing
//! the town owes itself next. While something is owed the Steward cuts wood and plants nothing.
mod land;
mod safety;

use aoe_sdk::{BuildingKind as B, Economy, EntityId, Stockpile, TileCoord};
use std::collections::{BTreeMap, VecDeque};

#[derive(Default)]
pub struct Start {
    /// Wood within 24 tiles of home, gold within 36.
    pub wood: u32,
    pub gold: u32,
    /// Percent of the ground within 22 tiles that can be walked on.
    pub open: u32,
    /// The nearest known enemy building, in tiles.
    pub foe: Option<i32>,
    pub poor: bool,
    /// The town is small and has not grown for four minutes.
    pub stalled: bool,
    pub menaced: u64,
    raid_at: Option<TileCoord>,
    /// Villagers on their way to a roof: which one, and until when.
    sheltering: BTreeMap<EntityId, (EntityId, u64)>,
    history: VecDeque<(u64, usize)>,
    /// What everything else waits for, and since when.
    pub owed: Option<(B, u64)>,
    /// Debts that could not be paid in time: until when the next one has its turn.
    waived: BTreeMap<B, u64>,
    /// Since when the town saves for an age, and until when it must not.
    saving_since: u64,
    saving_off: u64,
}

impl Start {
    pub fn hard(&self) -> bool {
        self.poor || self.stalled
    }

    pub fn under_threat(&self, now: u64, hz: u64) -> bool {
        self.menaced > 0 && now < self.menaced + 150 * hz
    }

    /// The first unpaid thing of the list. A debt that is not paid in two and a half minutes
    /// steps aside for a while: waiting for ever is how towns stand still.
    pub fn owe(&mut self, ladder: &[(B, bool)], now: u64, hz: u64) -> Option<B> {
        self.waived.retain(|_, until| *until > now);
        let want = ladder
            .iter()
            .find(|(k, missing)| *missing && !self.waived.contains_key(k));
        let Some((kind, _)) = want else {
            self.owed = None;
            return None;
        };
        match self.owed {
            Some((old, since)) if old == *kind => {
                if now > since + 150 * hz {
                    self.waived.insert(old, now + 70 * hz);
                    self.owed = None;
                    return None;
                }
            }
            _ => self.owed = Some((*kind, now)),
        }
        Some(*kind)
    }

    /// An age is saved for only when its price is close at the present income: a Town Center
    /// that stands still for ten minutes costs twenty Villagers.
    pub fn save_for(
        &mut self,
        price: Stockpile,
        eco: &Economy,
        reach: f64,
        now: u64,
        hz: u64,
    ) -> bool {
        let s = eco.stockpile();
        let r = eco.state.recent_deliveries;
        let wait = |need: u32, have: u32, income: f64| {
            f64::from(need.saturating_sub(have)) / income.max(1.0)
        };
        let far = wait(price.food, s.food, r[0] as f64).max(wait(price.gold, s.gold, r[2] as f64));
        if now < self.saving_off || far > reach {
            self.saving_since = 0;
            return false;
        }
        if self.saving_since == 0 {
            self.saving_since = now;
        }
        if now > self.saving_since + 170 * hz {
            self.saving_since = 0;
            self.saving_off = now + 100 * hz;
            return false;
        }
        true
    }
}

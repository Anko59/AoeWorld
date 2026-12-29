//! One treasury per realm. The slider follows each resource's own high water
//! mark. Keeping today's stock instead freezes four absolute amounts.
use crate::{BuildingKind, EconomyError, GameWorld, PlayerEconomy, Stockpile};
use aoe_core::{PlayerId, TileCoord};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Reserve {
    peak: [u32; 4],
    share: Option<u8>,
    kept: [u32; 4],
    // A refused purchase remains visible between office turns. Never used to
    // decide whether a purchase succeeds.
    blocked: [u32; 4],
    until: u64,
    refusals: u64,
}

impl Default for Reserve {
    fn default() -> Self {
        Self {
            peak: [0; 4],
            share: Some(10),
            kept: [0; 4],
            blocked: [0; 4],
            until: 0,
            refusals: 0,
        }
    }
}

impl Stockpile {
    pub fn amounts(self) -> [u32; 4] {
        [self.food, self.wood, self.gold, self.stone]
    }
}

impl PlayerEconomy {
    /// Current stock counts towards the peak on read. Remember it just
    /// before a debit, even for income earned and spent in the same tick.
    pub(crate) fn debit_stock(&mut self) -> &mut Stockpile {
        self.reserve.peak = self.reserve_peaks();
        &mut self.stockpile
    }

    /// Moving an already paid queue entry refunds and recharges it internally.
    /// Only the balances on either side were available to the realm.
    pub(crate) fn transferred_payment(&mut self, before: &Self) {
        self.reserve.peak = before.reserve_peaks();
    }

    pub fn reserve_peaks(&self) -> [u32; 4] {
        let stock = self.stockpile.amounts();
        std::array::from_fn(|i| self.reserve.peak[i].max(stock[i]))
    }

    pub fn reserve_share(&self) -> Option<u8> {
        self.reserve.share
    }

    pub fn manager_reserve(&self) -> [u32; 4] {
        match self.reserve.share {
            None => self.reserve.kept,
            Some(share) => self
                .reserve_peaks()
                .map(|n| (u64::from(n) * u64::from(share)).div_ceil(100) as u32),
        }
    }

    pub fn manager_funds(&self) -> [u32; 4] {
        let stock = self.stockpile.amounts();
        let floor = self.manager_reserve();
        std::array::from_fn(|i| stock[i].saturating_sub(floor[i]))
    }

    pub(crate) fn manager_stock(&self) -> Stockpile {
        let [food, wood, gold, stone] = self.manager_funds();
        Stockpile {
            food,
            wood,
            gold,
            stone,
        }
    }

    pub fn reserve_wait(&self, tick: u64) -> [bool; 4] {
        if tick >= self.reserve.until {
            return [false; 4];
        }
        let funds = self.manager_funds();
        let stock = self.stockpile.amounts();
        std::array::from_fn(|i| {
            funds[i] < self.reserve.blocked[i] && self.reserve.blocked[i] <= stock[i]
        })
    }

    pub(crate) fn reserve_refusals(&self) -> u64 {
        self.reserve.refusals
    }

    pub(crate) fn hash_reserve(&self, hash: &mut blake3::Hasher) {
        hash.update(&[self.reserve.share.unwrap_or(u8::MAX)]);
        for n in self.reserve_peaks().into_iter().chain(self.reserve.kept) {
            hash.update(&n.to_le_bytes());
        }
    }

    pub(crate) fn check_reserve(
        &mut self,
        cost: Stockpile,
        tick: u64,
        hz: u64,
    ) -> Result<(), EconomyError> {
        let need = cost.amounts();
        let free = self.manager_funds();
        if (0..4).all(|i| free[i] >= need[i]) {
            return Ok(());
        }
        let stock = self.stockpile.amounts();
        if (0..4).all(|i| stock[i] >= need[i]) {
            if tick >= self.reserve.until {
                self.reserve.blocked = [0; 4];
            }
            for i in 0..4 {
                if free[i] < need[i] {
                    self.reserve.blocked[i] = need[i];
                }
            }
            self.reserve.until = tick.saturating_add(5 * hz);
            self.reserve.refusals = self.reserve.refusals.saturating_add(1);
        }
        Err(EconomyError::InsufficientResources)
    }
}

impl GameWorld {
    /// None keeps the stocks at execution, including earlier orders this tick.
    pub fn issue_manager_reserve(
        &mut self,
        player: PlayerId,
        share: Option<u8>,
    ) -> Result<(), EconomyError> {
        if share.is_some_and(|s| s > 100) {
            return Err(EconomyError::InvalidReserve);
        }
        let state = self
            .economy
            .players
            .get_mut(&player)
            .ok_or(EconomyError::NotOwner)?;
        state.reserve.share = share;
        state.reserve.kept = if share.is_none() {
            state.stockpile.amounts()
        } else {
            [0; 4]
        };
        state.reserve.blocked = [0; 4];
        Ok(())
    }

    /// Synchronous office turn or recorded council order, independent of
    /// diagnostic issuer tracking. Direct orders use the ordinary treasury.
    pub fn with_manager_funds<T>(&mut self, act: impl FnOnce(&mut Self) -> T) -> T {
        self.with_spending_authority(true, act)
    }

    pub(crate) fn with_spending_authority<T>(
        &mut self,
        managed: bool,
        act: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(&mut self.economy.managed, managed);
        let result = act(self);
        self.economy.managed = previous;
        result
    }

    pub(crate) fn check_manager_funds(
        &mut self,
        player: PlayerId,
        cost: Stockpile,
    ) -> Result<(), EconomyError> {
        self.economy
            .players
            .get_mut(&player)
            .ok_or(EconomyError::NotOwner)?
            .check_reserve(cost, self.tick.0, u64::from(self.config.tick_hz))
    }

    pub(in crate::game_world::economy) fn check_foundation_funds(
        &mut self,
        player: PlayerId,
        kind: BuildingKind,
        tile: TileCoord,
        cost: Stockpile,
    ) -> Result<(), EconomyError> {
        if self.economy.managed
            && !((kind.is_barrier() || kind.is_tower() || kind == BuildingKind::Castle)
                && self.office_danger_at(player, tile))
        {
            self.check_manager_funds(player, cost)?;
        }
        Ok(())
    }
}

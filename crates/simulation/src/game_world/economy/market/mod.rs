//! AoE II DE Market commodity trading: one per-player gold price per
//! resource, moved by the player's own trades. The Genie dat carries no
//! trading fields (the bounded surveys in `aoe-harness assets dat-table` and
//! the SiegeEngineers extractions cited by docs/economy/feudal.md expose
//! neither prices nor the Guilds fee), so the constants are DE's documented
//! engine rules: prices start at 100 gold per 100 units, buying costs the
//! price plus a 30% commission, selling pays the price minus 30%, every trade
//! moves the price 3 gold, and prices stay within [20, 9999]. Between trades
//! a price holds for one game minute, then drifts back toward the starting
//! price by one gold each interval.
use super::{BuildingKind, EconomyError};
use crate::GameWorld;
use aoe_core::{EntityId, MARKET_MAX_PRICE, MARKET_MIN_PRICE, PlayerId};
use aoe_map::ResourceKind;

mod recovery;
pub(crate) use recovery::{MarketCommodity, MarketRecovery};

/// The single current market rules table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MarketRules {
    /// Units per trade; prices are quoted per this amount.
    pub trade_amount: u32,
    /// Starting price in gold per trade.
    pub base_price: u16,
    pub min_price: u16,
    pub max_price: u16,
    /// Commission in ten-thousandths; 3000 is DE's 30%.
    pub commission_permyriad: u16,
    /// Gold the price moves on every trade.
    pub price_step: u16,
}
pub const MARKET_RULES: MarketRules = MarketRules {
    trade_amount: 100,
    base_price: 100,
    min_price: MARKET_MIN_PRICE,
    max_price: MARKET_MAX_PRICE,
    commission_permyriad: 3000,
    price_step: 3,
};
impl MarketRules {
    /// Buying 100 units costs the price plus the commission.
    pub fn buy_cost(&self, price: u16) -> u32 {
        u32::from(price) * u32::from(10_000 + self.commission_permyriad) / 10_000
    }
    /// Selling 100 units pays the price minus the commission.
    pub fn sell_proceeds(&self, price: u16) -> u32 {
        u32::from(price) * u32::from(10_000 - self.commission_permyriad) / 10_000
    }
    /// `buy_cost` for a player with these technologies (Guilds halve the fee).
    pub fn buy_cost_with(&self, price: u16, researched: crate::TechMask) -> u32 {
        let fee = crate::market_commission_permyriad(self.commission_permyriad, researched);
        u32::from(price) * u32::from(10_000 + fee) / 10_000
    }
    /// `sell_proceeds` for a player with these technologies.
    pub fn sell_proceeds_with(&self, price: u16, researched: crate::TechMask) -> u32 {
        let fee = crate::market_commission_permyriad(self.commission_permyriad, researched);
        u32::from(price) * u32::from(10_000 - fee) / 10_000
    }
    pub fn raise(&self, price: u16) -> u16 {
        price.saturating_add(self.price_step).min(self.max_price)
    }
    pub fn lower(&self, price: u16) -> u16 {
        price.saturating_sub(self.price_step).max(self.min_price)
    }
    /// One recovery step toward the starting price, never past it.
    pub fn recover(&self, price: u16) -> u16 {
        match price.cmp(&self.base_price) {
            std::cmp::Ordering::Less => price + 1,
            std::cmp::Ordering::Equal => price,
            std::cmp::Ordering::Greater => price - 1,
        }
    }
}

/// The player's commodity prices, in gold per 100 units.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarketPrices {
    pub wood: u16,
    pub food: u16,
    pub stone: u16,
}
impl Default for MarketPrices {
    fn default() -> Self {
        Self {
            wood: MARKET_RULES.base_price,
            food: MARKET_RULES.base_price,
            stone: MARKET_RULES.base_price,
        }
    }
}
impl MarketPrices {
    /// `None` for gold: gold is the market's currency, not a commodity.
    pub fn price(&self, kind: ResourceKind) -> Option<u16> {
        match kind {
            ResourceKind::Wood => Some(self.wood),
            ResourceKind::Food => Some(self.food),
            ResourceKind::Stone => Some(self.stone),
            ResourceKind::Gold => None,
        }
    }
    pub fn set(&mut self, kind: ResourceKind, price: u16) {
        match kind {
            ResourceKind::Wood => self.wood = price,
            ResourceKind::Food => self.food = price,
            ResourceKind::Stone => self.stone = price,
            ResourceKind::Gold => {}
        }
    }
}

impl super::Stockpile {
    /// Adds to the matching stockpile field; the market never depletes.
    pub(crate) fn market_add(&mut self, kind: ResourceKind, amount: u32) {
        let field = match kind {
            ResourceKind::Food => &mut self.food,
            ResourceKind::Wood => &mut self.wood,
            ResourceKind::Gold => &mut self.gold,
            ResourceKind::Stone => &mut self.stone,
        };
        *field = field.saturating_add(amount);
    }
    /// Removes `amount` of `kind`, or reports the shortfall.
    pub(crate) fn market_take(&mut self, kind: ResourceKind, amount: u32) -> bool {
        let field = match kind {
            ResourceKind::Food => &mut self.food,
            ResourceKind::Wood => &mut self.wood,
            ResourceKind::Gold => &mut self.gold,
            ResourceKind::Stone => &mut self.stone,
        };
        if *field < amount {
            return false;
        }
        *field -= amount;
        true
    }
}

impl GameWorld {
    /// One game minute in world ticks: recovery is one point per minute.
    /// Owner, 2026-12-15: the market must not be an infinite converter, so a
    /// dumped price stays dumped for a long time.
    fn market_recovery_interval(&self) -> u64 {
        60 * u64::from(self.config.tick_hz).max(1)
    }

    /// Market lots executed by all players, buys and sells together.
    pub fn market_lots_traded(&self) -> u64 {
        self.economy.market_lots_traded
    }

    /// Recover only commodities whose full interval has elapsed since their
    /// last successful trade or recovery step.
    pub(crate) fn recover_market_prices(&mut self) {
        let now = self.tick.0;
        let interval = self.market_recovery_interval();
        let recovery = &mut self.economy.market_recovery;
        while let Some((player, commodity)) = recovery.pop_due(now) {
            let Some(state) = self.economy.players.get_mut(&player) else {
                continue;
            };
            let price = commodity.price(&mut state.market_prices);
            *price = MARKET_RULES.recover(*price);
            if *price != MARKET_RULES.base_price {
                recovery.schedule((player, commodity), now.saturating_add(interval));
            }
        }
    }

    /// Buy 100 units of `kind` for gold at the player's current price plus
    /// commission; then that price rises by the step, within the clamp.
    pub fn issue_market_buy(
        &mut self,
        player: PlayerId,
        market: EntityId,
        kind: ResourceKind,
    ) -> Result<(), EconomyError> {
        let market_kind = self.market_kind(player, market)?;
        if market_kind != BuildingKind::Market {
            return Err(EconomyError::NoMarket);
        }
        let price = self
            .economy
            .players
            .get(&player)
            .and_then(|state| state.market_prices.price(kind))
            .ok_or(EconomyError::InvalidResource)?;
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let cost = MARKET_RULES.buy_cost_with(price, researched);
        let interval = self.market_recovery_interval();
        let Some(state) = self.economy.players.get_mut(&player) else {
            return Err(EconomyError::NotOwner);
        };
        if state.stockpile.gold < cost {
            return Err(EconomyError::InsufficientResources);
        }
        // No fallible work follows these mutations.
        state.stockpile.gold -= cost;
        state.stockpile.market_add(kind, MARKET_RULES.trade_amount);
        state.clear_funded_shortage();
        let price = MARKET_RULES.raise(price);
        state.market_prices.set(kind, price);
        self.economy.market_lots_traded += 1;
        self.economy
            .market_recovery
            .after_trade(player, kind, price, self.tick.0, interval);
        Ok(())
    }

    /// Sell 100 units of `kind` for gold at the player's current price minus
    /// commission; then that price falls by the step, within the clamp.
    pub fn issue_market_sell(
        &mut self,
        player: PlayerId,
        market: EntityId,
        kind: ResourceKind,
    ) -> Result<(), EconomyError> {
        let market_kind = self.market_kind(player, market)?;
        if market_kind != BuildingKind::Market {
            return Err(EconomyError::NoMarket);
        }
        let price = self
            .economy
            .players
            .get(&player)
            .and_then(|state| state.market_prices.price(kind))
            .ok_or(EconomyError::InvalidResource)?;
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let proceeds = MARKET_RULES.sell_proceeds_with(price, researched);
        let interval = self.market_recovery_interval();
        let Some(state) = self.economy.players.get_mut(&player) else {
            return Err(EconomyError::NotOwner);
        };
        if !state.stockpile.market_take(kind, MARKET_RULES.trade_amount) {
            return Err(EconomyError::InsufficientResources);
        }
        // No fallible work follows these mutations.
        state.stockpile.gold = state.stockpile.gold.saturating_add(proceeds);
        let price = MARKET_RULES.lower(price);
        state.market_prices.set(kind, price);
        self.economy.market_lots_traded += 1;
        self.economy
            .market_recovery
            .after_trade(player, kind, price, self.tick.0, interval);
        Ok(())
    }
    /// Up to `lots` consecutive 100-unit trades. This is exactly what pressing
    /// the single-trade button `lots` times would do: every lot is priced at
    /// the price the previous lot left (so a large order walks the price down
    /// or up by `price_step` per lot until the clamp), and the order stops at
    /// the first lot the stockpile cannot pay for. It returns how many lots
    /// executed; none executed returns the reason the first lot failed.
    pub fn issue_market_trade(
        &mut self,
        player: PlayerId,
        market: EntityId,
        kind: ResourceKind,
        buy: bool,
        lots: u32,
    ) -> Result<u32, EconomyError> {
        let market_kind = self.market_kind(player, market)?;
        if market_kind != BuildingKind::Market {
            return Err(EconomyError::NoMarket);
        }
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let interval = self.market_recovery_interval();
        let Some(state) = self.economy.players.get_mut(&player) else {
            return Err(EconomyError::NotOwner);
        };
        let mut price = state
            .market_prices
            .price(kind)
            .ok_or(EconomyError::InvalidResource)?;
        let mut done = 0;
        while done < lots {
            if buy {
                let cost = MARKET_RULES.buy_cost_with(price, researched);
                if state.stockpile.gold < cost {
                    break;
                }
                state.stockpile.gold -= cost;
                state.stockpile.market_add(kind, MARKET_RULES.trade_amount);
                price = MARKET_RULES.raise(price);
            } else {
                if !state.stockpile.market_take(kind, MARKET_RULES.trade_amount) {
                    break;
                }
                let proceeds = MARKET_RULES.sell_proceeds_with(price, researched);
                state.stockpile.gold = state.stockpile.gold.saturating_add(proceeds);
                price = MARKET_RULES.lower(price);
            }
            done += 1;
        }
        if done == 0 {
            return Err(EconomyError::InsufficientResources);
        }
        state.clear_funded_shortage();
        state.market_prices.set(kind, price);
        self.economy.market_lots_traded += u64::from(done);
        self.economy
            .market_recovery
            .after_trade(player, kind, price, self.tick.0, interval);
        Ok(done)
    }
    /// The completed building a trade names; ownership and completion first.
    fn market_kind(&self, player: PlayerId, id: EntityId) -> Result<BuildingKind, EconomyError> {
        let building = self
            .economy
            .buildings
            .get(&id)
            .ok_or(EconomyError::UnknownEntity)?;
        if building.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !building.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        Ok(building.kind)
    }
}

//! Bounded ordinary market trades; proceeds are usable only after observation.
use aoe_sdk::rules::MARKET_PRICE_STEP;
use aoe_sdk::{BuildingKind, EntityId, Order, TradeResource};

use super::buildorder::next_stone_cost;
use crate::context::{Context, OrderBudgetExhausted};

const LOT_SIZE: i64 = 100;

/// The AI refuses to sell below this price: dumping recovers only one point
/// per game minute, so a cheap sale stays cheap for a long time.
pub(crate) const AI_MIN_SELL_PRICE: u16 = 50;
/// A realm out of wood sells down to the market's own lowest price (20).
pub(crate) const AI_STARVED_SELL_PRICE: u16 = 20;
/// The AI refuses to buy above this price.
pub(crate) const AI_MAX_BUY_PRICE: u16 = 300;

/// Send one market order, then rest until the next interval.
fn trade(
    ctx: &mut Context<'_>,
    name: &str,
    order: Order,
    interval: u64,
) -> Result<(), OrderBudgetExhausted> {
    ctx.order_or_stop(name, order)?;
    ctx.board.cool("market", ctx.tick, interval);
    Ok(())
}

pub fn step(ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
    let cfg = ctx.config;
    let Some(eco) = ctx.economy.clone() else {
        return Ok(());
    };
    let market_quote = |ctx: &Context<'_>, price, buy| {
        aoe_sdk::rules::market_quote_for(ctx.civilisation(), &eco.researched, price, buy)
    };
    if ctx.board.cooling("market", ctx.tick) {
        return Ok(());
    }
    let Some(market) = ctx
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Market && b.complete)
        .map(|b| EntityId(b.id))
    else {
        return Ok(());
    };
    let stocks = [eco.food, eco.wood, eco.gold, eco.stone].map(i64::from);
    let reserves = [
        cfg.market_food_reserve,
        ctx.market_wood_reserve(),
        cfg.market_gold_reserve,
        cfg.market_stone_reserve,
    ]
    .map(i64::from);
    let choices = [
        (1, TradeResource::Wood, eco.wood_price),
        (0, TradeResource::Food, eco.food_price),
        (3, TradeResource::Stone, eco.stone_price),
    ];
    let bulk = ctx.castle();
    let spent = ctx.spent.map(i64::from);
    let gold = i64::from(eco.gold) - spent[2];
    let interval = cfg.market_interval_seconds * ctx.hz();
    let stone_goal = i64::from(next_stone_cost(ctx));
    let stone_short = i64::from(eco.stone) - spent[3] < stone_goal;
    let gold_reserve = i64::from(cfg.market_gold_reserve);
    // A realm out of wood can raise neither camps, fields, houses nor a new
    // Town Center, so its idle villagers stay idle for good (#2290: 800 idle
    // beside 170,000 food and 50 wood). The market is its only way back:
    // gold goes to wood before stone, whatever the reserve, and food sells at
    // any price the market allows.
    let wood_starved = stocks[1] - spent[1] < reserves[1] / 2;
    if stone_short && ctx.castle() && !wood_starved {
        let quote = market_quote(ctx, eco.stone_price, true);
        if eco.stone_price <= AI_MAX_BUY_PRICE
            && gold >= i64::from(cfg.market_stone_gold_floor) + i64::from(quote)
            && ctx.try_spend([0, 0, quote, 0])?
        {
            let order = Order::MarketBuy {
                building: market,
                resource: TradeResource::Stone,
            };
            return trade(ctx, "market_buy", order, interval);
        }
    }
    if wood_starved && eco.wood_price <= AI_MAX_BUY_PRICE {
        let quote = market_quote(ctx, eco.wood_price, true);
        if gold >= i64::from(quote) && ctx.try_spend([0, 0, quote, 0])? {
            let order = Order::MarketBuy {
                building: market,
                resource: TradeResource::Wood,
            };
            return trade(ctx, "market_buy", order, interval);
        }
    }
    let sell_floor = if wood_starved {
        AI_STARVED_SELL_PRICE
    } else {
        AI_MIN_SELL_PRICE
    };
    if (if bulk { gold } else { i64::from(eco.gold) }) < gold_reserve {
        let surplus: [i64; 4] = std::array::from_fn(|i| stocks[i] - reserves[i]);
        let available: [i64; 4] = std::array::from_fn(|i| surplus[i] - spent[i]);
        let offered = if bulk { available } else { surplus };
        // The largest surplus among those that still fetch a price: a glut of food at a spoiled
        // price must not keep the realm from selling its wood.
        let mut best: Option<(usize, TradeResource, u16)> = None;
        for choice in choices.iter().filter(|choice| choice.2 >= sell_floor) {
            if best.is_none_or(|best| offered[choice.0] > offered[best.0]) {
                best = Some(*choice);
            }
        }
        let Some((mut i, mut kind, mut price)) = best else {
            return Ok(());
        };
        let mut lots;
        if bulk {
            let quote = i64::from(market_quote(ctx, price, false));
            if quote == 0 {
                return Ok(());
            }
            let needed = (gold_reserve - gold + quote - 1).div_euclid(quote);
            lots = available[i]
                .div_euclid(LOT_SIZE)
                .min(needed)
                .min(i64::from(cfg.market_max_sale_lots));
        } else {
            lots = i64::from(available[i] > LOT_SIZE);
        }
        if lots <= 0 && bulk && gold < i64::from(cfg.market_stone_gold_floor) {
            // A stalled market can release stone held above both the next
            // construction bill and a buffer. Preserve the buffer on the buy side.
            let floor = i64::from(cfg.market_emergency_stone_reserve).max(stone_goal + LOT_SIZE);
            lots = i64::from(cfg.market_emergency_sale_lots)
                .min((i64::from(eco.stone) - spent[3] - floor).div_euclid(LOT_SIZE));
            (i, kind, price) = (3, TradeResource::Stone, eco.stone_price);
        }
        if price < sell_floor || market_quote(ctx, price, false) == 0 {
            return Ok(());
        }
        // Each lot lowers the price by one step, so cap the order where its
        // last lot still sells at or above the floor.
        let floor_lots =
            (i64::from(price) - i64::from(sell_floor)) / i64::from(MARKET_PRICE_STEP) + 1;
        lots = lots.min(floor_lots);
        if lots <= 0 {
            return Ok(());
        }
        let mut cost = [0u32; 4];
        cost[i] = (lots * LOT_SIZE) as u32;
        ctx.spend(cost)?;
        let order = if lots == 1 {
            Order::MarketSell {
                building: market,
                resource: kind,
            }
        } else {
            Order::MarketTrade {
                building: market,
                resource: kind,
                buy: false,
                lots: lots as u32,
            }
        };
        let name = if lots == 1 {
            "market_sell"
        } else {
            "market_trade"
        };
        trade(ctx, name, order, interval)?;
    } else if gold > gold_reserve {
        for (i, kind, price) in &choices[..2] {
            if stocks[*i] < reserves[*i] / 2 && *price <= AI_MAX_BUY_PRICE {
                let cost = [0, 0, market_quote(ctx, *price, true), 0];
                if ctx.try_spend(cost)? {
                    let order = Order::MarketBuy {
                        building: market,
                        resource: *kind,
                    };
                    trade(ctx, "market_buy", order, interval)?;
                }
                return Ok(());
            }
        }
    }
    Ok(())
}

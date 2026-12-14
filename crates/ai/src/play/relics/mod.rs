//! Site the Monastery with the same fog-filtered relic view as a person playing the match.
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::dist2;
use crate::view::Tile;
use aoe_sdk::{BuildingKind, EntityId, Order, UnitKind};

/// Site the Monastery near a visible relic close to one of our villages.
pub(super) fn monastery_anchor(ctx: &Context<'_>) -> Option<Tile> {
    if !ctx.castle() {
        return None;
    }
    let range = collect_range_sq(ctx);
    ctx.world
        .relics()?
        .ground
        .iter()
        .flat_map(|relic| {
            let at = relic.position.tile_floor();
            let tile = (at.x, at.y);
            ctx.centers
                .iter()
                .map(move |&center| (dist2(center, tile), tile))
        })
        .filter(|(distance, _)| *distance <= range)
        .min()
        .map(|(_, tile)| tile)
}

fn collect_range_sq(ctx: &Context<'_>) -> i64 {
    i64::from(ctx.config.relic_collect_distance).pow(2)
}

/// Do what a person does with the Monastery: train a monk, send it to a relic it can see,
/// and garrison the carrier in the nearest Monastery with room.
pub fn step(ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
    if !ctx.castle() || ctx.board.cooling("church", ctx.tick) {
        return Ok(());
    }
    let Some(view) = ctx.world.relics() else {
        return Ok(());
    };
    let (carriers, ground) = (view.carriers.clone(), view.ground.clone());
    let monasteries: Vec<_> = ctx
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Monastery && b.complete)
        .filter(|b| !view.monasteries.iter().any(|m| m.id.0 == b.id && m.full))
        .cloned()
        .collect();
    let Some(first) = monasteries.first() else {
        return Ok(());
    };
    let wait = 30 * ctx.hz();
    let monks: Vec<_> = ctx
        .units
        .iter()
        .filter(|u| u.alive && u.kind == UnitKind::Monk)
        .cloned()
        .collect();
    if monks.is_empty() {
        if first.idle
            && ctx.free_population() > 0
            && ctx.try_spend(ctx.unit_price(UnitKind::Monk))?
        {
            let order = Order::Train {
                building: EntityId(first.id),
                kind: UnitKind::Monk,
            };
            ctx.order_or_stop("train", order)?;
            ctx.queued += 1;
            ctx.board.cool("church", ctx.tick, wait);
        }
        return Ok(());
    }
    let order = if let Some(carrier) = monks
        .iter()
        .find(|m| carriers.binary_search(&EntityId(m.id)).is_ok())
    {
        let mut candidates: Vec<_> = monasteries.iter().collect();
        candidates.sort_by_key(|b| (dist2(b.center(), carrier.tile()), b.id));
        let mut chosen = None;
        for b in candidates {
            match ctx.land_access(carrier.tile(), b.center()) {
                Some(true) => {
                    chosen = Some(b.id);
                    break;
                }
                Some(false) => {}
                None => return Ok(()),
            }
        }
        chosen.map(|building| Order::Garrison {
            unit: EntityId(carrier.id),
            building: EntityId(building),
        })
    } else {
        let range = collect_range_sq(ctx);
        let nearest = |relic: &&aoe_sdk::GroundRelic| {
            let at = relic.position.tile_floor();
            monasteries
                .iter()
                .map(|b| dist2(b.center(), (at.x, at.y)))
                .min()
                .unwrap_or(i64::MAX)
        };
        let relic = ground
            .iter()
            .min_by_key(|r| (nearest(r), r.id))
            .filter(|r| nearest(r) <= range);
        let monk = monks.iter().find(|m| m.idle);
        relic.zip(monk).map(|(relic, monk)| {
            Order::Relic(aoe_sdk::RelicAction::PickUp {
                monk: EntityId(monk.id),
                relic: relic.id,
            })
        })
    };
    if let Some(order) = order {
        ctx.order_or_stop("church", order)?;
        ctx.board.cool("church", ctx.tick, wait);
    }
    Ok(())
}

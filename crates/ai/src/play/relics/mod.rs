//! Use the same fog-filtered relic orders as a person playing the match.
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::dist2;
use crate::view::Tile;
use aoe_core::CivicGoal;
use aoe_sdk::{BuildingKind, EntityId, Order, TileCoord};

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

pub fn step(ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
    if !ctx.castle() || ctx.board.cooling("church", ctx.tick) {
        return Ok(());
    }
    let Some(headquarters) = ctx
        .center
        .as_ref()
        .filter(|home| home.complete)
        .map(|home| EntityId(home.id))
    else {
        return Ok(());
    };
    let Some(view) = ctx.world.relics() else {
        return Ok(());
    };
    let range = collect_range_sq(ctx);
    let mut monasteries = ctx
        .buildings
        .iter()
        .filter(|building| building.kind == BuildingKind::Monastery && building.complete)
        .filter(|building| {
            !view
                .monasteries
                .iter()
                .any(|m| m.id.0 == building.id && m.full)
        });
    let carrier = ctx
        .units
        .iter()
        .find(|unit| unit.alive && view.carriers.binary_search(&EntityId(unit.id)).is_ok());
    let site = if let Some(carrier) = carrier {
        let mut candidates: Vec<_> = monasteries
            .map(|building| {
                (
                    dist2(building.center(), carrier.tile()),
                    EntityId(building.id),
                )
            })
            .collect();
        candidates.sort_unstable();
        let candidates: Vec<_> = candidates.into_iter().map(|(_, id)| id).collect();
        ctx.world
            .first_reachable_monastery(carrier.tile(), &candidates)
            .map(|id| id.0)
    } else {
        monasteries
            .by_ref()
            .filter_map(|building| {
                let from = building.center();
                let nearest = view
                    .ground
                    .iter()
                    .map(|relic| {
                        let ground = relic.position.tile_floor();
                        dist2(from, (ground.x, ground.y))
                    })
                    .min()?;
                (nearest <= range).then_some((nearest, building.id))
            })
            .min()
            .map(|(_, id)| id)
    };
    if let Some((x, y)) = site.and_then(|id| {
        ctx.buildings
            .iter()
            .find(|building| building.id == id)
            .map(|building| building.center())
    }) {
        ctx.order_or_stop(
            "church",
            Order::Civic {
                headquarters,
                goal: CivicGoal::Relics,
                at: TileCoord::new(x, y),
                receiver: aoe_core::CivicReceiver::Realm,
            },
        )?;
        let wait = 30 * ctx.hz();
        ctx.board.cool("church", ctx.tick, wait);
    }
    Ok(())
}

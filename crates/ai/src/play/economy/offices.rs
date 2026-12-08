//! The Town Center offices that run the realm's economy, as the AI sees them: their domains,
//! and the villagers none of them reaches.
use aoe_sdk::{BuildingKind, EntityId, Order, TileCoord};

use super::{Done, unemployed};
use crate::context::Context;
use crate::geometry::dist2;
use crate::view::{Tile, Unit};

/// Seconds a villager no Town Center reaches by land is not walked again.
const HOMELESS_SECONDS: u64 = 300;
/// Seconds between two walks of one villager.
const WALK_SECONDS: u64 = 60;

/// The economy buildings the offices raise and staff themselves.
pub fn steward_builds(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::House
            | BuildingKind::Farm
            | BuildingKind::Mill
            | BuildingKind::LumberCamp
            | BuildingKind::MiningCamp
    )
}

/// Each seated office's Town Center: its centre and a tile beside it.
fn domains(ctx: &Context<'_>) -> Vec<(Tile, Tile)> {
    ctx.buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::TownCenter && b.complete && b.steward.is_some())
        .map(|b| (b.center(), (b.x - 1, b.y + b.height)))
        .collect()
}

/// Walk every unemployed villager that no office manages and no domain covers to the nearest
/// Town Center whose office it can reach. Inside a domain, the office adopts it.
pub fn place_strays(ctx: &mut Context<'_>) -> Done {
    let domains = domains(ctx);
    if domains.is_empty() {
        return Ok(());
    }
    let reach = i64::from(ctx.config.steward_domain_tiles).pow(2);
    let strays: Vec<Unit> = ctx
        .villagers
        .iter()
        .filter(|v| {
            v.managed_by.is_none()
                && unemployed(v)
                && !ctx.busy.contains(&v.id)
                && !ctx.reserved_workers.contains(&v.id)
                && domains
                    .iter()
                    .all(|(center, _)| dist2(*center, v.tile()) > reach)
        })
        .cloned()
        .collect();
    for villager in strays {
        let tile = villager.tile();
        let Some(&(_, door)) = domains
            .iter()
            .min_by_key(|(center, _)| dist2(*center, tile))
        else {
            continue;
        };
        walk_home(ctx, &villager, door)?;
    }
    Ok(())
}

/// Send a villager toward a Town Center along a proved land route, once a minute at most. A
/// refused proof is kept: the villager is not walked again for five minutes (rule 3 of #1524).
fn walk_home(ctx: &mut Context<'_>, villager: &Unit, door: Tile) -> Done {
    let (walk, homeless) = (
        format!("home:{}", villager.id),
        format!("homeless:{}", villager.id),
    );
    if ctx.board.cooling(&walk, ctx.tick) || ctx.board.cooling(&homeless, ctx.tick) {
        return Ok(());
    }
    match ctx.land_access(villager.tile(), door) {
        Some(true) => {}
        Some(false) => {
            let wait = HOMELESS_SECONDS * ctx.hz();
            ctx.board.cool(&homeless, ctx.tick, wait);
            ctx.board.bump("walk_unreachable");
            return Ok(());
        }
        None => return Ok(()), // no land query left this decision
    }
    let order = Order::Move {
        unit: EntityId(villager.id),
        to: TileCoord::new(door.0, door.1),
    };
    ctx.order_or_stop("move", order)?;
    let wait = WALK_SECONDS * ctx.hz();
    ctx.board.cool(&walk, ctx.tick, wait);
    ctx.board.bump("walked_to_steward");
    Ok(())
}

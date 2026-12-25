//! Who was sent to build what. A villager's task reads `Moving` until he
//! arrives, so only the AI's own orders tell a walking builder from a free one.
use aoe_sdk::{Order, TileCoord, TileRect, UnitTask};

use crate::blackboard::{Blackboard, Errand};
use crate::context::Context;
use crate::roster::building_size;
use crate::view::Building;

/// Seconds a builder who does not arrive holds his site.
const HOLD_SECONDS: u64 = 60;
/// Seconds an order may take to show in the villager's task.
const SETTLE_SECONDS: u64 = 2;

/// Remember where an order sends its villagers; any other job ends the errand.
pub(crate) fn record(ctx: &mut Context<'_>, order: &Order, workers: &[u32]) {
    let site = match order {
        Order::Build { kind, origin, .. } => {
            let (width, height) = building_size(*kind);
            Some(TileRect::from_xywh(origin.x, origin.y, width, height))
        }
        Order::BuildBridge { from, to, .. } => Some(TileRect::new(
            TileCoord::new(from.x.min(to.x), from.y.min(to.y)),
            TileCoord::new(from.x.max(to.x) + 1, from.y.max(to.y) + 1),
        )),
        Order::Construct { building, .. } => ctx
            .buildings
            .iter()
            .find(|b| b.id == building.0)
            .map(footprint),
        _ => None,
    };
    let since = ctx.tick;
    for id in workers {
        match site {
            Some(site) => {
                ctx.board.builders.insert(*id, Errand { site, since });
            }
            None => {
                ctx.board.builders.remove(id);
            }
        }
    }
}

/// End the errands that are over: the villager is dead or does something else,
/// the site is finished or gone, or he did not get there in time.
pub(super) fn refresh(ctx: &mut Context<'_>) {
    let (tick, hz) = (ctx.tick, ctx.hz());
    let mut before = std::mem::take(&mut ctx.board.builders);
    for villager in &ctx.villagers {
        let Some(mut errand) = before.remove(&villager.id) else {
            continue;
        };
        if !villager.alive {
            continue;
        }
        let waited = tick.saturating_sub(errand.since);
        if matches!(villager.task, UnitTask::Building | UnitTask::Seeding) {
            errand.since = tick;
        } else if waited >= SETTLE_SECONDS * hz {
            // Idle, or hired for other work: he is not on his way any more.
            if villager.task != UnitTask::Moving
                || villager.gathering.is_some()
                || !unfinished(&ctx.buildings, errand.site)
            {
                continue;
            }
            if waited >= HOLD_SECONDS * hz {
                ctx.board.gave_up.insert(villager.id, errand.site);
                ctx.board.bump("builders_gave_up");
                continue;
            }
        }
        ctx.board.builders.insert(villager.id, errand);
    }
    let buildings = &ctx.buildings;
    ctx.board
        .gave_up
        .retain(|_, site| unfinished(buildings, *site));
}

/// Whether a villager sent to `site` still holds it.
pub(super) fn on_way(board: &Blackboard, site: TileRect) -> bool {
    board.builders.values().any(|e| overlap(e.site, site))
}

/// Whether villager `id` was sent to `site` and never got there.
pub(super) fn failed(board: &Blackboard, id: u32, site: TileRect) -> bool {
    board.gave_up.get(&id).is_some_and(|at| overlap(*at, site))
}

fn unfinished(buildings: &[Building], site: TileRect) -> bool {
    buildings
        .iter()
        .any(|b| !b.complete && overlap(footprint(b), site))
}

fn footprint(building: &Building) -> TileRect {
    TileRect::from_xywh(building.x, building.y, building.width, building.height)
}

fn overlap(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

//! Soldiers shut in between the realm's own buildings.
//!
//! Nobody builds on people, so a town that fills its streets closes up round
//! the soldiers who wait there, and a wood or a river closes a yard together
//! with one house. Such soldiers never march again. The realm pulls down the
//! cheapest of its buildings that leads them out, one at a time.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use aoe_sdk::{BuildingKind, EntityId, Order};

use super::{Done, ManagementManager};
use crate::context::Context;
use crate::view::Tile;

/// Time between two looks, and so between two buildings.
const LOOK_SECONDS: u64 = 20;
/// Time to the next look when no place waits to be opened.
const QUIET_SECONDS: u64 = 60;
/// A place closed for less may open by itself.
const SHUT_SECONDS: u64 = 40;
/// Before a place without a way out is looked at again.
const RETRY_SECONDS: u64 = 300;
/// What one more building costs beside its price: fewer is better.
const TROUBLE: u32 = 50;

/// What it costs to pull down a building of `kind`; `None` when it stays.
fn toll(ctx: &Context<'_>, kind: BuildingKind) -> Option<u32> {
    let stays = matches!(
        kind,
        BuildingKind::TownCenter | BuildingKind::Castle | BuildingKind::Wonder
    ) || (kind != BuildingKind::House && ctx.count(kind, true) <= 1);
    (!stays).then(|| ctx.building_price(kind).iter().sum::<u32>() + TROUBLE)
}

impl ManagementManager {
    pub fn open_pockets(&mut self, ctx: &mut Context<'_>) -> Done {
        if ctx.board.cooling("pockets", ctx.tick) {
            return Ok(());
        }
        let (now, hz) = (ctx.tick, ctx.hz());
        // What the soldiers on each tile cost.
        let mut standing = BTreeMap::<Tile, u32>::new();
        let mut prices = BTreeMap::new();
        for unit in ctx.army.iter().chain(&ctx.led) {
            if unit.alive && ctx.land_soldier(unit.kind) {
                let price = *prices
                    .entry(unit.kind)
                    .or_insert_with(|| ctx.unit_price(unit.kind).iter().sum::<u32>());
                *standing.entry(unit.tile()).or_default() += price;
            }
        }
        let tiles: Vec<Tile> = standing.keys().copied().collect();
        let mut places: Vec<(u32, Tile)> = ctx
            .world
            .closed_grounds(&tiles)
            .into_iter()
            .filter_map(|ground| {
                let worth = ground.iter().filter_map(|at| standing.get(at)).sum();
                Some((worth, *ground.first()?))
            })
            .collect();
        places.sort_unstable_by_key(|&(worth, place)| (Reverse(worth), place));
        let known = std::mem::take(&mut ctx.board.shut_in);
        for &(_, place) in &places {
            let after = known.get(&place).copied();
            let after = after.unwrap_or(now + SHUT_SECONDS * hz);
            ctx.board.shut_in.insert(place, after);
        }
        for (worth, place) in places {
            if ctx.board.shut_in[&place] > now {
                continue;
            }
            let way = ctx.world.way_out(place, &|kind| toll(ctx, kind));
            // Soldiers who cost less than the way out stay where they are.
            let Some((building, _)) = way.filter(|&(_, cost)| cost <= worth) else {
                ctx.board.shut_in.insert(place, now + RETRY_SECONDS * hz);
                continue;
            };
            // The next building, for this place or another, waits a look.
            ctx.board.cool("pockets", now, LOOK_SECONDS * hz);
            let entities = vec![EntityId(building)];
            ctx.order_or_stop("way_out", Order::Delete { entities })?;
            ctx.board.bump("ways_out_opened");
            return Ok(());
        }
        let due = ctx.board.shut_in.values().min();
        let wait = due.map_or(u64::MAX, |due| due.saturating_sub(now));
        let wait = wait.clamp(LOOK_SECONDS * hz, QUIET_SECONDS * hz);
        ctx.board.cool("pockets", now, wait);
        Ok(())
    }
}

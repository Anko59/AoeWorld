//! Bounded formation routing shared by the field army and staging orders
//! (`ai/aoe_ai/play/combat/march.py`).
use std::collections::BTreeMap;

use aoe_sdk::{EntityId, Order, TileCoord};

use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{centroid, dist};
use crate::play::scouting::mission_destination;
use crate::view::{Tile, Unit};
use crate::worker_view::focus_army;

/// A group of soldiers: its map cell, and the soldier's id when it marches alone.
type Cell = (i64, i64, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Attack,
    Counter,
    Search,
    CounterSearch,
    Recall,
    Rally,
}

impl Purpose {
    fn name(self) -> &'static str {
        match self {
            Purpose::Attack | Purpose::Counter | Purpose::Search | Purpose::CounterSearch => {
                "attack"
            }
            Purpose::Recall => "recall",
            Purpose::Rally => "rally",
        }
    }
}

pub fn march(
    ctx: &mut Context<'_>,
    army: &[Unit],
    middle: Tile,
    goal: Tile,
    purpose: Purpose,
) -> Result<(), OrderBudgetExhausted> {
    ctx.config.strategy.march(ctx, army, middle, goal, purpose)
}

pub(crate) fn plan(
    ctx: &mut Context<'_>,
    army: &[Unit],
    middle: Tile,
    goal: Tile,
    purpose: Purpose,
) -> Result<(), OrderBudgetExhausted> {
    let config = ctx.config;
    let pause = (config.march_pause_seconds * ctx.hz()) as i64;
    let stall = (config.march_stall_seconds * ctx.hz()) as i64;
    let side = config.march_group_tiles;
    let recalling = purpose == Purpose::Recall;
    let searching = matches!(purpose, Purpose::Search | Purpose::CounterSearch);
    let countering = matches!(purpose, Purpose::Counter | Purpose::CounterSearch);
    let attacking = searching || countering || purpose == Purpose::Attack;
    let tick = ctx.tick as i64;
    let mut cells: BTreeMap<Cell, Vec<Unit>> = BTreeMap::new();
    for soldier in army {
        // A soldier that is fighting is never re-ordered: a recall or a hop
        // would walk it out of the fight it is winning.
        if ctx.busy.contains(&soldier.id) || soldier.attack_target.is_some() {
            continue;
        }
        // A normal march cannot replace an active order. Most of a large
        // column is already walking, so skip both history lookups for it.
        if !soldier.idle && !recalling && !countering {
            continue;
        }
        let last = ctx
            .board
            .marched
            .get(&soldier.id)
            .map_or(-pause, |t| *t as i64);
        // A soldier still walking an order to this very goal keeps it: the
        // Recall or Counter of a new raid or launch replaces the order of
        // soldiers sent elsewhere or idle, not of those already on their way
        // (stage-late: most formation orders were replaced 10 to 100 ticks
        // after they began, 32 to 128 tiles from where they were going, #2246).
        let sent = ctx.board.march_sent.get(&soldier.id);
        let under_way = !soldier.idle && sent.is_some_and(|sent| sent.2 == goal);
        let replace = !under_way
            && ((recalling && last < ctx.board.raid_started)
                || (countering && last < ctx.board.attack_launch_tick as i64));
        // A soldier told to go to this goal and still standing where the order
        // found it keeps that order: the server accepted it and a route is
        // being found or the way is jammed. Asking again every pause only
        // piled up formation orders (#1928); it is asked again after the stall
        // interval. One that moved on gets its next hop at once.
        let committed = sent.is_some_and(|sent| sent.0 == soldier.tile() && sent.2 == goal);
        let wait = if committed { stall.max(pause) } else { pause };
        if !(replace || (soldier.idle && tick - last >= wait)) {
            continue;
        }
        let independent = attacking
            && ctx
                .board
                .cooling(&format!("march-alone:{}", soldier.id), ctx.tick);
        let key = (
            i64::from(soldier.x.div_euclid(side)),
            i64::from(soldier.y.div_euclid(side)),
            if independent {
                i64::from(soldier.id)
            } else {
                -1
            },
        );
        cells.entry(key).or_default().push(soldier.clone());
    }

    let keys: Vec<Cell> = cells.keys().copied().collect();
    // `bisect_right`: the first cell past the one the last march stopped at.
    let start = match ctx.board.march_after.get(purpose.name()) {
        Some(after) => keys.partition_point(|key| key <= after),
        None => 0,
    };
    for cell in keys[start..].iter().chain(&keys[..start]) {
        if ctx.orders >= ctx.order_limit || (!attacking && ctx.land_budget_exhausted()) {
            return Ok(());
        }
        ctx.board
            .march_after
            .insert(purpose.name().to_owned(), *cell);
        let mut soldiers = cells.remove(cell).unwrap_or_default();
        let tiles: Vec<Tile> = soldiers.iter().map(Unit::tile).collect();
        let mut origin = centroid(&tiles).unwrap_or(middle);
        if searching {
            // A cell can straddle a river and even its centroid can be on
            // another island. Share the answer among soldiers on one tile.
            let mut locations = BTreeMap::new();
            for tile in tiles.into_iter().chain([origin]) {
                locations.insert(tile, false);
            }
            let unique: Vec<_> = locations.keys().copied().collect();
            let Some(reachable) = ctx.land_reachable_each(middle, &unique) else {
                return Ok(());
            };
            for (answer, connected) in locations.values_mut().zip(reachable) {
                *answer = connected;
            }
            soldiers.retain(|u| locations[&u.tile()]);
            let Some(first) = soldiers.first() else {
                continue;
            };
            if !locations[&origin] {
                origin = first.tile();
            }
        } else if !ctx.knows_land(origin) {
            origin = soldiers
                .iter()
                .map(Unit::tile)
                .find(|t| ctx.knows_land(*t))
                .unwrap_or(origin);
        }
        let mut target = ctx.land_hop(origin, goal);
        let exploring =
            target == origin && attacking && (!ctx.knows_land(origin) || !ctx.knows_land(goal));
        // The edge of known land the army can reach comes before a point in
        // the unknown: the server found 26k of S2's attack-moves unreachable
        // (#1202), each costing a frontier walk on its side.
        // Only a march that can continue into the unknown skips a close edge.
        if target == origin
            && purpose != Purpose::Rally
            && let Some(reachable) = ctx.land_frontier(origin, goal)
            && (!exploring || dist(origin, reachable) > f64::from(side) / 2.0)
        {
            target = ctx.land_hop(origin, reachable);
        }
        if target == origin && exploring {
            target = mission_destination(ctx, goal).unwrap_or(origin);
        }
        if target == origin && recalling && (!ctx.knows_land(origin) || !ctx.knows_land(goal)) {
            // A player can order a short move toward their own raided base
            // when their terrain view is elsewhere. The server checks the hop.
            let reach = (f64::from(config.march_hop_tiles) / dist(origin, goal).max(1.0)).min(1.0);
            let step =
                |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * reach).round_ties_even() as i32;
            target = ctx.unrefused((step(origin.0, goal.0), step(origin.1, goal.1)));
        }
        if target == origin {
            if purpose != Purpose::Rally && !ctx.knows_land(origin) {
                focus_army(ctx, origin);
            }
            continue;
        }
        // Soldiers idle on the tile the same hop already left them on gain
        // nothing from it again: the server accepted it and they did not
        // move. Repeating it was a third of the formation orders (#978).
        let sent = &ctx.board.march_sent;
        if soldiers.iter().all(|u| {
            sent.get(&u.id)
                .is_some_and(|s| (s.0, s.1) == (u.tile(), target))
        }) {
            continue;
        }
        let marched = &ctx.board.marched;
        soldiers.sort_by_key(|u| (marched.get(&u.id).map_or(-pause, |t| *t as i64), u.id));
        for members in soldiers.chunks(config.march_group_members) {
            if ctx.orders >= ctx.order_limit {
                return Ok(());
            }
            let order = Order::FormationMove {
                units: members.iter().map(|u| EntityId(u.id)).collect(),
                formation: config.army_formation,
                to: TileCoord::new(target.0, target.1),
                queued: false,
                attack_move: attacking,
            };
            ctx.order_or_stop("formation_move", order)?;
            ctx.board
                .bump(&format!("formation_moves_{}", purpose.name()));
            for unit in members {
                ctx.board.marched.insert(unit.id, ctx.tick);
                ctx.board
                    .march_sent
                    .insert(unit.id, (unit.tile(), target, goal));
                ctx.board
                    .march_progress
                    .insert(unit.id, (unit.tile(), ctx.tick));
            }
            if recalling {
                *ctx.board
                    .stats
                    .entry("defenders_recalled".to_owned())
                    .or_insert(0) += members.len() as u64;
            }
        }
    }
    Ok(())
}

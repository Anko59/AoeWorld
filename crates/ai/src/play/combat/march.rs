//! Bounded formation routing shared by the field army and staging orders
//! (`ai/aoe_ai/play/combat/march.py`).
use std::collections::BTreeMap;

use aoe_sdk::{EntityId, Order, TileCoord};

use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{centroid, dist, dist_to_leg};
use crate::play::scouting::plausible_destinations;
use crate::view::{Tile, Unit};
use crate::worker_view::focus_army;

/// A group of soldiers: its map cell, and the soldier's id when it marches alone.
type Cell = (i64, i64, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Attack,
    Counter,
    Recall,
    Rally,
}

impl Purpose {
    fn name(self) -> &'static str {
        match self {
            Purpose::Attack | Purpose::Counter => "attack",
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

/// Whether a soldier recalled to one point of a town already goes where a new
/// point of that town needs them: `sent` is their tile, hop and goal when they
/// were ordered. A town attacked on a wide front moves the nearest raider's
/// tile from one end to the other, and every fresh point used to turn the whole
/// army around, 25 to 145 ticks after it had last been turned.
fn still_serves(ctx: &Context<'_>, at: Tile, sent: (Tile, Tile, Tile), goal: Tile) -> bool {
    let (_, hop, old) = sent;
    let near = f64::from(ctx.config.defend_radius);
    // The defenders within this radius of the point fight there without a
    // new order, whether they arrive beside it or pass by it.
    if dist(old, goal) <= near || dist_to_leg(at, hop, goal) <= near {
        return true;
    }
    // The rest of their hop is on the way (at most a quarter of its steps are
    // lost): from its end they are sent on to the point of that moment.
    let rest = dist(at, hop);
    rest + dist(hop, goal) - dist(at, goal) <= rest / 4.0
}

/// Whether a soldier has moved since a recall last left it its order. One
/// who stands blocked is told again, as every raid point used to do: near
/// enemies `recover_marches` does not stop it, so nothing else would.
fn gets_on(ctx: &mut Context<'_>, soldier: &Unit, ordered: i64, pause: i64) -> bool {
    let now = (soldier.tile(), ctx.tick, ordered);
    let kept = ctx.board.march_kept.entry(soldier.id).or_insert(now);
    if kept.2 != ordered || dist(kept.0, now.0) >= 2.0 {
        *kept = now;
    }
    (ctx.tick.saturating_sub(kept.1) as i64) < pause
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
    let attacking = matches!(purpose, Purpose::Attack | Purpose::Counter);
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
        if !soldier.idle && !recalling && purpose != Purpose::Counter {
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
        let sent = ctx.board.march_sent.get(&soldier.id).copied();
        let under_way = !soldier.idle
            && sent.is_some_and(|sent| {
                sent.2 == goal
                    || (recalling
                        && still_serves(ctx, soldier.tile(), sent, goal)
                        && gets_on(ctx, soldier, last, pause))
            });
        let replace = !under_way
            && ((recalling && last < ctx.board.raid_started)
                || (purpose == Purpose::Counter && last < ctx.board.attack_launch_tick as i64));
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
        if !ctx.knows_land(origin) {
            origin = soldiers
                .iter()
                .map(Unit::tile)
                .find(|t| ctx.knows_land(*t))
                .unwrap_or(origin);
        }
        let mut target = ctx.land_hop(origin, goal);
        // A guess into the unknown is asked once. When the server refused it,
        // the tiles beside it are as unknown as it was: the army goes to the
        // edge of the land it can prove, or stays, instead of asking for one
        // neighbour after another.
        let guess =
            if target == origin && attacking && !(ctx.knows_land(origin) && ctx.knows_land(goal)) {
                plausible_destinations(ctx, goal)
                    .next()
                    .filter(|tile| !ctx.board.bad_moves.contains(tile))
            } else {
                None
            };
        // The edge of known land the army can reach comes before a point in
        // the unknown: the server found 26k of S2's attack-moves unreachable
        // (#1202), each costing a frontier walk on its side.
        // Only a march that can continue into the unknown skips a close edge.
        if target == origin
            && purpose != Purpose::Rally
            && let Some(reachable) = ctx.land_frontier(origin, goal)
            && (guess.is_none() || dist(origin, reachable) > f64::from(side) / 2.0)
        {
            target = ctx.land_hop(origin, reachable);
        }
        if target == origin
            && let Some(guess) = guess
        {
            target = guess;
        }
        if target == origin && recalling && (!ctx.knows_land(origin) || !ctx.knows_land(goal)) {
            // A player can order a short move toward their own raided base
            // when their terrain view is elsewhere. The server checks the hop.
            let reach = (f64::from(config.march_hop_tiles) / dist(origin, goal).max(1.0)).min(1.0);
            let step =
                |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * reach).round_ties_even() as i32;
            let step = (step(origin.0, goal.0), step(origin.1, goal.1));
            if !ctx.board.bad_moves.contains(&step) {
                target = step;
            }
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

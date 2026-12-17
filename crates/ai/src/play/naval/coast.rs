//! Find opponents on the water even when neither side has a warship yet.
//! Only the server knows whether a firing position is reachable.
use aoe_sdk::{BuildingKind, EntityId, Order, TileCoord, Visibility};

use super::Done;
use crate::context::{Context, Lines};
use crate::geometry::dist2;
use crate::play::combat::CombatManager;
use crate::roster::profile;
use crate::view::{Tile, Unit, View};
use std::cell::OnceCell;
use std::collections::{BTreeSet, VecDeque};

/// Even a fishing boat or a Dock makes this a contested coast. Keep the
/// composition for choosing a counter without copying the nearby land army.
pub(super) fn shipping(ctx: &Context<'_>, port: Tile) -> Option<Lines> {
    let radius = i64::from(ctx.config.fort_threat_radius).pow(2);
    let mut ships = Lines::default();
    for enemy in &ctx.enemies {
        if enemy.alive && dist2(port, enemy.tile()) <= radius && profile(enemy.kind).naval {
            ships.add(enemy.kind, 1);
        }
    }
    let contested = ships.iter().next().is_some()
        || ctx.enemy_buildings().iter().any(|b| {
            b.kind == BuildingKind::Dock
                && b.visible
                && b.hp > 0
                && dist2(port, b.center()) <= radius
        });
    contested.then_some(ships)
}

fn ready(ctx: &Context<'_>, ship: &Unit) -> bool {
    ship.alive
        && ship.idle
        && !ship.moving
        && ship.attack_target.is_none()
        && !ctx.busy.contains(&ship.id)
        && !ctx.board.cooling(&format!("fleet:{}", ship.id), ctx.tick)
        && !ctx.board.tracked.values().any(|t| {
            matches!(
                t.order,
                Order::Attack { unit, .. } | Order::Move { unit, .. } if unit.0 == ship.id
            )
        })
}

pub(super) struct Channel<'a> {
    world: &'a dyn View,
    detour_budget: usize,
    blocked: OnceCell<Vec<aoe_sdk::TileRect>>,
}

impl<'a> Channel<'a> {
    pub(super) fn new(ctx: &Context<'a>) -> Self {
        Self {
            world: ctx.world,
            detour_budget: ctx.config.naval_detour_budget,
            blocked: OnceCell::new(),
        }
    }

    pub(super) fn open(&self, at: Tile) -> bool {
        self.world.known_water(at)
            && !self
                .blocked
                .get_or_init(|| self.world.water_obstacles())
                .iter()
                .any(|rect| rect.contains(TileCoord::new(at.0, at.1)))
    }

    /// A diagonal needs both corners wet. Follow a bend beside a dry corner
    /// instead, still advancing along at least one of the requested axes.
    pub(super) fn advance(&self, at: Tile, (x, y): Tile) -> Option<Tile> {
        if x == at.0 || y == at.1 {
            return self.open((x, y)).then_some((x, y));
        }
        let east_west = (x, at.1);
        let north_south = (at.0, y);
        match (self.open(east_west), self.open(north_south)) {
            (true, true) if self.open((x, y)) => Some((x, y)),
            (true, _) => Some(east_west),
            (_, true) => Some(north_south),
            _ => None,
        }
    }

    /// Nearest explored water tile beside the fog, found by a bounded
    /// breadth-first walk, so a bend no straight ray follows is still scouted.
    fn frontier(&self, ship: &Unit, bad: &BTreeSet<Tile>) -> Option<Tile> {
        let start = ship.tile();
        let mut queue = VecDeque::from([start]);
        let mut seen = BTreeSet::from([start]);
        let (width, height) = self.world.map_size();
        let mut expanded = 0;
        while let Some((x, y)) = queue.pop_front() {
            expanded += 1;
            if expanded > self.detour_budget * 8 {
                break;
            }
            for next in [(x, y - 1), (x - 1, y), (x + 1, y), (x, y + 1)] {
                if !(0..width).contains(&next.0)
                    || !(0..height).contains(&next.1)
                    || !seen.insert(next)
                {
                    continue;
                }
                if self.world.visibility(next) == Visibility::Unexplored {
                    if (x, y) != start && !bad.contains(&(x, y)) {
                        return Some((x, y));
                    }
                } else if self.open(next) {
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Search only when the direct approach stalls. Cardinal steps cannot cut
    /// dry corners. Prefer nearer tiles and break ties in coordinate order.
    fn detour(&self, start: Tile, goal: Tile, range: i64) -> bool {
        let mut pending = BTreeSet::from([(dist2(start, goal), start)]);
        let mut seen = BTreeSet::from([start]);
        for _ in 0..self.detour_budget {
            let Some((_, (x, y))) = pending.pop_first() else {
                break;
            };
            for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if seen.insert(next) && self.open(next) {
                    let d = dist2(next, goal);
                    if d <= range {
                        return true;
                    }
                    pending.insert((d, next));
                }
            }
        }
        false
    }

    fn approach(&self, mut at: Tile, goal: Tile, range: i64) -> bool {
        while dist2(at, goal) > range {
            let x = at.0 + (goal.0 - at.0).signum();
            let y = at.1 + (goal.1 - at.1).signum();
            let Some(next) = self.advance(at, (x, y)) else {
                return self.detour(at, goal, range);
            };
            at = next;
        }
        true
    }
}

fn target(ctx: &Context<'_>, ship: &Unit, water: &Channel<'_>) -> Option<u32> {
    let weapon = ctx.unit_profile(ship.kind);
    // Ships with a contact weapon fight from the adjacent tile.
    let range = i64::from(weapon.range.max(1)).pow(2);
    let minimum = i64::from(weapon.min_range).pow(2);
    let close = i64::from(ctx.config.combat_engage_tiles).pow(2);
    let reach = i64::from(ctx.config.fort_threat_radius).pow(2);
    let available = |id| CombatManager::default().available_target(ctx, ship.id, id);
    // Engage threats in local waters before chasing a distant contact.
    let units = ctx.enemies.iter().filter(|e| e.alive).filter_map(|e| {
        let d = dist2(ship.tile(), e.tile());
        if d > reach || d < minimum {
            return None;
        }
        let row = profile(e.kind);
        // Don't pursue a fleeing land unit inland.
        if (d > range && !row.naval && (e.moving || d > close))
            || !available(e.id)
            || !water.approach(ship.tile(), e.tile(), range)
        {
            return None;
        }
        let priority = match (row.naval, row.armed) {
            (true, true) => 0,
            (true, false) => 1,
            _ => 2,
        };
        Some((d > close, priority, d, e.hp, e.id))
    });
    let buildings = ctx
        .enemy_buildings()
        .iter()
        .filter(|b| b.visible && b.hp > 0)
        .filter_map(|b| {
            let nearest = (
                ship.x.clamp(b.x, b.x + b.width - 1),
                ship.y.clamp(b.y, b.y + b.height - 1),
            );
            let d = dist2(ship.tile(), nearest);
            let dock = b.kind == BuildingKind::Dock;
            let coast = i64::from(ctx.config.naval_scout_tiles).pow(2);
            // In half tiles the nearest edge is one step closer than
            // the nearest tile centre on each non-overlapping axis.
            let gap = |delta: i32| (2 * i64::from(delta).abs() - 1).max(0);
            let edge_squared = gap(ship.x - nearest.0).pow(2) + gap(ship.y - nearest.1).pow(2);
            (edge_squared >= 4 * minimum
                && d <= (if dock { reach } else { coast.max(range) })
                && available(b.id)
                && water.approach(ship.tile(), nearest, range))
            .then_some((d > close, if dock { 3 } else { 4 }, d, b.hp, b.id))
        });
    units.chain(buildings).min().map(|(_, _, _, _, id)| id)
}

/// Sail to the fog edge along explored water, following bends in the bank.
fn explore(ctx: &Context<'_>, ship: &Unit, water: &Channel<'_>) -> Option<Tile> {
    let mut best = None;
    let (width, height) = ctx.world.map_size();
    for (dx, dy) in [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ] {
        let mut last = ship.tile();
        for n in 1..=ctx.config.naval_scout_tiles {
            let at = (last.0 + dx, last.1 + dy);
            if !(0..width).contains(&at.0) || !(0..height).contains(&at.1) {
                break;
            }
            if ctx.world.visibility(at) == Visibility::Unexplored {
                if n > 1 && !ctx.board.bad_moves.contains(&last) {
                    best = best.max(Some((dist2(ship.tile(), last), last)));
                }
                break;
            }
            let Some(next) = water.advance(last, at) else {
                break;
            };
            last = next;
        }
    }
    best.map(|(_, at)| at)
}

fn command(ctx: &mut Context<'_>, id: u32, name: &str, order: Order) -> Done {
    ctx.order_or_stop(name, order)?;
    let wait = ctx.config.naval_settle_seconds * ctx.hz();
    ctx.board.cool(&format!("fleet:{id}"), ctx.tick, wait);
    ctx.require_order_budget()
}

/// Fight before exploring, including before a player has a working Dock.
pub(super) fn dispatch(ctx: &mut Context<'_>) -> Done {
    if ctx.fleet.is_empty() {
        return Ok(());
    }
    let water = Channel::new(ctx);
    for i in 0..ctx.fleet.len() {
        let ship = &ctx.fleet[i];
        if ready(ctx, ship)
            && let Some(target) = target(ctx, ship, &water)
        {
            let unit = EntityId(ship.id);
            command(
                ctx,
                unit.0,
                "attack",
                Order::Attack {
                    unit,
                    target: EntityId(target),
                },
            )?;
        }
    }
    for i in 0..ctx.fleet.len() {
        let ship = &ctx.fleet[i];
        if !ready(ctx, ship) {
            continue;
        }
        let key = format!("naval-scout:{}", ship.id);
        if ctx.board.cooling(&key, ctx.tick) {
            continue;
        }
        let spot =
            explore(ctx, ship, &water).or_else(|| water.frontier(ship, &ctx.board.bad_moves));
        if let Some((x, y)) = spot {
            let unit = EntityId(ship.id);
            command(
                ctx,
                unit.0,
                "move",
                Order::Move {
                    unit,
                    to: TileCoord::new(x, y),
                },
            )?;
        } else {
            // Recheck the shore less often in a fully explored inlet.
            let wait = ctx.config.attack_refusal_wait_seconds * ctx.hz();
            ctx.board.cool(&key, ctx.tick, wait);
        }
    }
    Ok(())
}

//! Follow a straight stretch of explored water. The transport scouts empty
//! until it has found a dry beach. No terrain reads beyond the fog.
use super::super::coast::Channel;
use super::*;
use crate::roster::profile;
use aoe_sdk::Visibility;

const DIRECTIONS: [Tile; 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
    (-1, -1),
];

#[derive(Clone, Copy, Debug)]
pub(super) enum Course {
    Explore { heading: Tile, edge: Tile },
    Land { beach: Tile, objective: Objective },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Objective {
    Attack(Tile),
    Settle,
}

pub(super) fn dock_site(ctx: &Context<'_>, home: Tile) -> Option<Tile> {
    let water = Channel::new(ctx);
    let (width, height) = ctx.world.map_size();
    DIRECTIONS
        .into_iter()
        .filter_map(|(dx, dy)| {
            for step in 1..=ctx.config.naval_scout_tiles {
                let at = (home.0 + step * dx, home.1 + step * dy);
                if !(0..width).contains(&at.0)
                    || !(0..height).contains(&at.1)
                    || ctx.world.visibility(at) == Visibility::Unexplored
                {
                    break;
                }
                if water.open(at) {
                    let next = (at.0 + dx, at.1 + dy);
                    return water.open(next).then_some(at);
                }
            }
            None
        })
        .min_by_key(|&at| dist2(at, home))
}

/// Find a berth on the seaward side, outside the Dock footprint.
pub(super) fn berth(ctx: &Context<'_>, dock: &crate::view::Building, home: Tile) -> Option<Tile> {
    let water = Channel::new(ctx);
    let (x, y) = dock.center();
    [
        (dock.x - 1, y),
        (dock.x + dock.width, y),
        (x, dock.y - 1),
        (x, dock.y + dock.height),
    ]
    .into_iter()
    .filter(|&t| water.open(t))
    .max_by_key(|&t| dist2(t, home))
}

fn heading_score(port: Tile, home: Tile, (x, y): Tile) -> i64 {
    let dot = i64::from((port.0 - home.0) * x + (port.1 - home.1) * y);
    dot * if x == 0 || y == 0 { 14 } else { 10 }
}

fn ray(
    ctx: &Context<'_>,
    water: &Channel<'_>,
    mut at: Tile,
    heading: Tile,
) -> Option<(Tile, bool)> {
    let (width, height) = ctx.world.map_size();
    let start = at;
    loop {
        let next = (at.0 + heading.0, at.1 + heading.1);
        if !(0..width).contains(&next.0) || !(0..height).contains(&next.1) {
            return None;
        }
        if ctx.world.visibility(next) == Visibility::Unexplored {
            return (at != start && !ctx.board.bad_moves.contains(&at)).then_some((at, false));
        }
        if dry_bank(ctx, next) {
            return Some((next, true));
        }
        if water.advance(at, next) != Some(next) {
            // Trees and occupied tiles often hide the point where a ray
            // hits land. Look along the same ship's adjacent shoreline.
            return adjacent_bank(ctx, at, next, None).map(|t| (t, true));
        }
        at = next;
    }
}

pub(super) fn target(ctx: &Context<'_>, port: Tile, beach: Tile) -> Option<Tile> {
    let reach = i64::from(ctx.config.settlement_spacing).pow(2);
    let nearby = |t: &Tile| dist2(*t, beach) <= reach && dist2(*t, beach) < dist2(*t, port);
    ctx.enemy_buildings()
        .iter()
        .filter(|b| b.hp > 0 && nearby(&b.center()))
        .map(|b| {
            // Formation moves onto an occupied footprint are refused.
            // Choose a known dry side for the attack move, even at a Dock.
            let (x, y) = b.center();
            [
                (b.x - 1, y),
                (b.x + b.width, y),
                (x, b.y - 1),
                (x, b.y + b.height),
            ]
            .into_iter()
            .filter(|&t| {
                ctx.world.land_known(t)
                    && ctx.world.passable(t) == Some(true)
                    && !ctx.board.bad_moves.contains(&t)
            })
            .min_by_key(|&t| dist2(t, beach))
            .unwrap_or_else(|| {
                crate::play::combat::CombatManager::default().approach(ctx, b, beach)
            })
        })
        .chain(
            ctx.enemies
                .iter()
                .filter(|u| u.alive && !profile(u.kind).naval)
                .map(Unit::tile)
                .filter(nearby),
        )
        .min_by_key(|&t| dist2(t, beach))
}

pub(super) fn objective(ctx: &mut Context<'_>, port: Tile, beach: Tile) -> Option<Objective> {
    if dist2(port, beach) < i64::from(ctx.config.landing_gap_tiles).pow(2)
        || ctx.board.cooling(&format!("beach:{beach:?}"), ctx.tick)
    {
        return None;
    }
    let from = ctx.home?;
    if !ctx.world.land_known(from) {
        return None;
    }
    let connected = ctx.land_access(from, beach)?;
    if let Some(goal) = target(ctx, port, beach) {
        if !raid_ready(ctx) {
            return None;
        }
        if connected {
            // Prefer marching unless a long walk around a bay or to a
            // ford would cost more than boarding and sailing directly.
            let route = ctx.land_route(from, beach)?;
            let direct = crate::geometry::dist(from, port) + crate::geometry::dist(port, beach);
            if route.len() as f64 <= direct * ctx.config.landing_detour {
                return None;
            }
        }
        return Some(Objective::Attack(goal));
    }
    if connected {
        return None;
    }
    (settlers_ready(ctx)
        && ctx.settlement_distance(beach) >= f64::from(ctx.config.settlement_spacing)
        && !ctx.buildings.iter().any(|b| {
            b.kind == TOWN
                && !b.complete
                && dist2(b.center(), beach) < i64::from(ctx.config.settlement_spacing).pow(2)
        }))
    .then_some(Objective::Settle)
}

pub(super) fn survey(
    ctx: &mut Context<'_>,
    port: Tile,
    at: Tile,
    bearing: Option<Tile>,
) -> Option<Course> {
    let water = Channel::new(ctx);
    let home = ctx.home?;
    let mut best = None;
    for dir in DIRECTIONS {
        if bearing.is_some_and(|heading| dir != heading) {
            continue;
        }
        let score = heading_score(port, home, dir);
        let Some((end, dry)) = ray(ctx, &water, at, dir) else {
            continue;
        };
        let (rank, choice) = if dry {
            let Some(objective) = objective(ctx, port, end) else {
                continue;
            };
            (
                if matches!(objective, Objective::Attack(_)) {
                    2
                } else {
                    1
                },
                Course::Land {
                    beach: end,
                    objective,
                },
            )
        } else {
            (
                0,
                Course::Explore {
                    heading: dir,
                    edge: end,
                },
            )
        };
        if best.as_ref().is_none_or(|(key, _)| (rank, score) > *key) {
            best = Some(((rank, score), choice));
        }
    }
    best.map(|(_, course)| course)
}

pub(super) fn approach(ctx: &Context<'_>, port: Tile, beach: Tile) -> Option<Tile> {
    let water = Channel::new(ctx);
    let at = (
        beach.0 + (port.0 - beach.0).signum(),
        beach.1 + (port.1 - beach.1).signum(),
    );
    water.open(at).then_some(at)
}

pub(super) fn adjacent_bank(
    ctx: &Context<'_>,
    at: Tile,
    beach: Tile,
    refused: Option<Tile>,
) -> Option<Tile> {
    DIRECTIONS
        .into_iter()
        .map(|(x, y)| (at.0 + x, at.1 + y))
        .filter(|&t| {
            Some(t) != refused
                && ctx.world.visibility(t) != Visibility::Unexplored
                && dry_bank(ctx, t)
                && !ctx.board.cooling(&format!("beach:{t:?}"), ctx.tick)
        })
        .min_by_key(|&t| dist2(t, beach))
}

/// Send one builder into explored ground at the edge of sight. Stay within
/// the site search, making progress inland without splitting the whole crew.
pub(super) fn explore_inland(
    ctx: &mut Context<'_>,
    crew: &[u32],
    port: Tile,
    beach: Tile,
) -> Option<(u32, Tile)> {
    let lead = ctx
        .villagers
        .iter()
        .filter(|v| crew.contains(&v.id))
        .max_by_key(|u| dist2(u.tile(), beach))?;
    if lead.moving {
        return None;
    }
    let (id, origin) = (lead.id, lead.tile());
    let radius = ctx.config.dock_search_radius;
    let (width, height) = ctx.world.map_size();
    let mut options = Vec::new();
    for (dx, dy) in DIRECTIONS {
        for step in (1..=radius).rev() {
            let at = (origin.0 + step * dx, origin.1 + step * dy);
            let d = dist2(at, beach);
            if !(0..width).contains(&at.0)
                || !(0..height).contains(&at.1)
                || d > i64::from(radius).pow(2)
                || d <= dist2(origin, beach)
                || dist2(at, port) <= dist2(beach, port)
                || ctx.world.visibility(at) == Visibility::Unexplored
                || !ctx.world.land_known(at)
                || ctx.world.passable(at) != Some(true)
                || ctx.board.bad_moves.contains(&at)
            {
                continue;
            }
            options.push((d, dist2(at, port), at));
            break;
        }
    }
    options.sort_unstable();
    options
        .into_iter()
        .rev()
        .map(|(_, _, at)| at)
        .find(|&at| ctx.land_reachable(origin, at))
        .map(|at| (id, at))
}

fn dry_bank(ctx: &Context<'_>, at: Tile) -> bool {
    ctx.world.land_known(at) && ctx.world.passable(at) == Some(true) && !ctx.world.known_water(at)
}

/// Follow explored water from the boarding area to a home-connected shore.
pub(super) fn home_bank(ctx: &mut Context<'_>, port: Tile) -> Option<(Tile, Tile)> {
    use std::collections::BTreeSet;
    let home = ctx.home?;
    let water = Channel::new(ctx);
    let mut pending = BTreeSet::from([(dist2(port, home), port)]);
    let mut seen = BTreeSet::from([port]);
    for _ in 0..ctx.config.naval_detour_budget {
        let (_, at) = pending.pop_first()?;
        if let Some(bank) = adjacent_bank(ctx, at, home, None)
            && ctx.land_reachable(home, bank)
        {
            return Some((at, bank));
        }
        for (dx, dy) in DIRECTIONS {
            let next = (at.0 + dx, at.1 + dy);
            if water.advance(at, next) == Some(next) && seen.insert(next) {
                pending.insert((dist2(next, home), next));
            }
        }
    }
    None
}

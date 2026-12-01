//! Candidate sites are ranked using the fog-filtered view of their approaches.
use aoe_sdk::{BuildingKind, TileCoord, TileRect};

use crate::blackboard::BuildSiteApproach;
use crate::context::Context;
use crate::geometry::dist2;
use crate::view::Tile;

pub(super) fn select(
    ctx: &mut Context<'_>,
    kind: BuildingKind,
    near: Tile,
    builders: &[u32],
    radius: i32,
    gap: i32,
) -> Option<Tile> {
    let layers = [
        (radius, gap),
        (radius, 0),
        (2 * radius, gap),
        (3 * radius, 0),
    ];
    if ctx.site_queries() >= ctx.config.site_queries_per_decision {
        return None;
    }
    let key = (kind, near, radius, gap);
    // Earlier managers can spend the whole land budget. In that case the
    // server judges the candidate, as it does when terrain is missing.
    if kind == BuildingKind::Dock || ctx.land_budget_exhausted() {
        let site = layers
            .into_iter()
            .find_map(|(reach, spacing)| ctx.find_build_site(kind, near, reach, spacing));
        if site.is_some() {
            ctx.board.build_site_searches.remove(&key);
        }
        return site;
    }

    let tick = ctx.tick;
    let timeout = ctx.config.plan_timeout_seconds * ctx.hz();
    ctx.board
        .build_site_searches
        .retain(|_, search| tick.saturating_sub(search.last_used) < timeout);
    let mut search = ctx
        .board
        .build_site_searches
        .remove(&key)
        .unwrap_or_default();
    let origins: Vec<Tile> = ctx
        .villagers
        .iter()
        .filter(|builder| builders.contains(&builder.id))
        .map(|builder| builder.tile())
        .collect();
    let name = format!("{kind:?}");
    let mut temporary = Vec::new();
    for &tile in &search.skipped {
        exclude(ctx, &name, tile, &mut temporary);
    }

    let mut preferred = None;
    let mut unseen = None;
    let mut exhausted = false;
    while ctx.site_queries() < ctx.config.site_queries_per_decision {
        let (reach, spacing) = layers[search.phase];
        let Some(found) = ctx.find_build_site(kind, near, reach, spacing) else {
            search.approach = None;
            search.phase += 1;
            if search.phase == layers.len() {
                // The widest layer with no spacing includes every other layer.
                // A fresh sweep can reconsider sites as terrain and builders change.
                exhausted = true;
                break;
            }
            continue;
        };
        match approach(ctx, kind, found, &origins, &mut search.approach) {
            Approach::Proven => {
                preferred = Some(found);
                break;
            }
            Approach::Unseen => {
                unseen.get_or_insert(found);
            }
            Approach::Unproven => {}
            Approach::Pending => break,
        }
        search.approach = None;
        search.skipped.insert(found);
        exclude(ctx, &name, found, &mut temporary);
        search.phase = (search.phase + 1) % layers.len();
    }
    for key in &temporary {
        ctx.board.bad_sites.remove(key);
    }
    let site = preferred.or(unseen);
    if site.is_none() && !exhausted {
        search.last_used = tick;
        ctx.board.build_site_searches.insert(key, search);
    }
    site
}

/// Let the site finder skip a candidate without recording a server refusal.
fn exclude(ctx: &mut Context<'_>, name: &str, tile: Tile, temporary: &mut Vec<(String, i32, i32)>) {
    let key = (name.to_owned(), tile.0, tile.1);
    if ctx.board.bad_sites.insert(key.clone()) {
        temporary.push(key);
    }
}

enum Approach {
    Proven,
    Unseen,
    Unproven,
    Pending,
}

fn approach(
    ctx: &mut Context<'_>,
    kind: BuildingKind,
    site: Tile,
    origins: &[Tile],
    pending: &mut Option<BuildSiteApproach>,
) -> Approach {
    let (x, y) = site;
    let footprint = TileRect::from_xywh(x, y, kind.side(), kind.depth());
    let right = footprint.max.x;
    let bottom = footprint.max.y;
    let side_entries = [(x - 1, y), (right, y), (x, y - 1), (x, bottom)];

    let (width, height) = ctx.world.map_size();
    let mut known = Vec::new();
    let mut unseen = false;
    for ey in (y - 1).max(0)..=bottom.min(height - 1) {
        for ex in (x - 1).max(0)..=right.min(width - 1) {
            if footprint.contains(TileCoord::new(ex, ey)) {
                continue;
            }
            let at = (ex, ey);
            if ctx.world.land_known(at) {
                known.push(at);
            } else if ctx.world.passable(at) != Some(false) {
                unseen = true;
            }
        }
    }
    let mut probes = Vec::new();
    for &from in origins {
        if ctx.world.land_known(from) {
            probes.extend(known.iter().map(|&at| (from, at)));
        } else {
            unseen = true;
        }
    }
    // Try one entry per side first, then other tiles around the perimeter.
    // The existing land budget leaves further checks for another decision.
    probes.sort_unstable_by_key(|&(from, at)| {
        (!side_entries.contains(&at), dist2(from, at), from, at)
    });
    probes.dedup();
    let (start, changed) = match pending.as_ref().filter(|check| check.site == site) {
        Some(check) if check.probes == probes => (check.next, false),
        Some(check) => (0, check.next > 0),
        None => (0, false),
    };
    for (next, &(from, at)) in probes.iter().enumerate().skip(start) {
        match ctx.land_access(from, at) {
            Some(true) => return Approach::Proven,
            Some(false) => {}
            None if unseen => return Approach::Unseen,
            // After retrying the changed approach, let later candidates get a
            // turn even when the crew keeps moving between decisions.
            None if changed => return Approach::Unproven,
            None => {
                *pending = Some(BuildSiteApproach { site, probes, next });
                return Approach::Pending;
            }
        }
    }
    if unseen {
        Approach::Unseen
    } else {
        Approach::Unproven
    }
}

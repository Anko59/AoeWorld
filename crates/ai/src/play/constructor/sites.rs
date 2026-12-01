//! Candidate sites are ranked using the fog-filtered view of their approaches.
use aoe_sdk::{BuildingKind, TileCoord, TileRect};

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
    let name = format!("{kind:?}");
    let mut preferred = None;
    let mut unseen = None;
    let mut skipped = Vec::new();
    // Earlier managers can spend the whole land budget. In that case the
    // server judges the candidate, as it does when terrain is missing.
    let no_land_budget = ctx.land_budget_exhausted();
    for (reach, spacing) in [
        (radius, gap),
        (radius, 0),
        (2 * radius, gap),
        (3 * radius, 0),
    ] {
        let Some(found) = ctx.find_build_site(kind, near, reach, spacing) else {
            continue;
        };
        if kind == BuildingKind::Dock || no_land_budget {
            preferred = Some(found);
            break;
        }
        match approach(ctx, kind, found, builders) {
            Approach::Proven => {
                preferred = Some(found);
                break;
            }
            Approach::Unseen => {
                unseen.get_or_insert(found);
            }
            Approach::Unproven => {}
        }
        // Exclude the site for the rest of this decision. Even a failed
        // route on observed ground can change when a worker moves.
        let key = (name.clone(), found.0, found.1);
        if ctx.board.bad_sites.insert(key.clone()) {
            skipped.push(key);
        }
    }
    for key in &skipped {
        ctx.board.bad_sites.remove(key);
    }
    preferred.or(unseen)
}

enum Approach {
    Proven,
    Unseen,
    Unproven,
}

fn approach(ctx: &mut Context<'_>, kind: BuildingKind, site: Tile, builders: &[u32]) -> Approach {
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
    for builder in &ctx.villagers {
        if !builders.contains(&builder.id) {
            continue;
        }
        let from = builder.tile();
        if ctx.world.land_known(from) {
            probes.extend(
                known
                    .iter()
                    .map(|&at| (!side_entries.contains(&at), dist2(from, at), from, at)),
            );
        } else {
            unseen = true;
        }
    }
    // Try one entry per side first, then other tiles around the perimeter.
    // The existing land budget leaves further checks for another decision.
    probes.sort_unstable();
    probes.dedup();
    for (_, _, from, at) in probes {
        match ctx.land_access(from, at) {
            Some(true) => return Approach::Proven,
            Some(false) => {}
            None => break,
        }
    }
    if unseen {
        Approach::Unseen
    } else {
        Approach::Unproven
    }
}

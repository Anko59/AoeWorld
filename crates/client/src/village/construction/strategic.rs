//! Far-view construction uses the ordinary placement and one grouped build order.
use super::*;
use aoe_protocol::CommandResult;
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(inline_js = "
export function far_build_preview(values, reason) { window.aoeNavigation?.strategic?.building?.preview(values, reason); }
export function far_build_result(message) { window.aoeNavigation?.strategic?.building?.result(message); }
")]
extern "C" {
    fn far_build_preview(values: &[f64], reason: &str);
    fn far_build_result(message: &str);
}

pub(crate) fn acknowledge(client: &mut Client, sequence: u64, result: CommandResult) {
    let Some(crew) = client.village.pending_far_builds.remove(&sequence) else {
        return;
    };
    far_build_result(match (result, crew) {
        (CommandResult::Accepted, 0) => {
            "Accepted 1 building order. Queued for nearby villagers. Select villagers first to send them."
        }
        (CommandResult::Accepted, _) => {
            "Accepted 1 building order. The selected villagers are on their way."
        }
        _ => map::feedback::order_message(result, None),
    });
}

pub(crate) fn connection_reset(client: &mut Client) {
    if !client.village.pending_far_builds.is_empty() {
        client.village.pending_far_builds.clear();
        far_build_result(
            "Connection reset; the previous building order was not confirmed. Check the site before trying again.",
        );
    }
}

pub(crate) fn preview(client: &Client) {
    let Some(kind) = client.village.placement else {
        far_build_preview(&[], "");
        return;
    };
    let Some(at) = client.pointer.and_then(|p| origin(client, p)) else {
        return;
    };
    let tiles = tiles(client, at).unwrap_or_default();
    let span = Span::new(client, kind, &tiles);
    let valid = span.valid();
    let skipping = valid && span.laid() < tiles.len();
    let reason = if skipping {
        "Click to place the pieces shown · blocked tiles are skipped · Esc cancels"
    } else if valid {
        "Click to place a foundation · Esc cancels"
    } else if !enabled(client, kind, 1) {
        "Insufficient resources, age or required buildings"
    } else if tiles
        .iter()
        .any(|t| map::terrain_tile(client, t.x, t.y).is_none())
        && client.map_content_hash.is_some()
    {
        "Loading site terrain · choose an explored, clear site"
    } else {
        "Site blocked, unexplored or outside the map · check the full footprint and banks"
    };
    let scale = f64::from(client.canvas.client_width()) / f64::from(client.canvas.width());
    let mut values = vec![f64::from(u8::from(valid))];
    // One diamond per footprint, for the pieces of a line that will be laid.
    for (&tile, fits) in tiles.iter().zip(&span.fits) {
        if skipping && !fits {
            continue;
        }
        let r = footprint(client, kind, tile);
        for [x, y] in [
            [r.min.x, r.min.y],
            [r.max.x, r.min.y],
            [r.max.x, r.max.y],
            [r.min.x, r.max.y],
        ] {
            let p = crate::playground::game::strategic::screen_position(
                client,
                [f64::from(x), f64::from(y)],
            );
            values.extend([p.x * scale, p.y * scale]);
        }
    }
    far_build_preview(&values, reason);
}

/// Only the site is fetched at far zoom, never the whole strategic viewport.
pub(crate) fn chunks(client: &Client) -> Vec<(i32, i32)> {
    let Some(kind) = client.village.placement else {
        return Vec::new();
    };
    let Some(at) = client.pointer.and_then(|p| origin(client, p)) else {
        return Vec::new();
    };
    let mut chunks = std::collections::BTreeSet::new();
    for tile in tiles(client, at).unwrap_or_default() {
        let r = footprint(client, kind, tile);
        for x in r.min.x..r.max.x {
            for y in r.min.y..r.max.y {
                if x >= 0
                    && y >= 0
                    && x < client.config.width_tiles
                    && y < client.config.height_tiles
                {
                    chunks.insert((
                        x.div_euclid(aoe_map::CHUNK_TILES),
                        y.div_euclid(aoe_map::CHUNK_TILES),
                    ));
                }
            }
        }
    }
    chunks.into_iter().collect()
}

pub(crate) fn submitting() {
    far_build_result("Submitting building order…");
}

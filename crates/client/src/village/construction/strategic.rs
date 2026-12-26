//! Far-view construction uses the ordinary placement and ordinary build orders.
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
    let answered = &mut client.village.far_builds_answered;
    answered[usize::from(result != CommandResult::Accepted)] += 1;
    // A compound is many orders: report them once the last one is answered.
    if client.village.pending_far_builds.is_empty() && client.village.unsent_camp.is_empty() {
        let [accepted, refused] = std::mem::take(answered);
        let refusal = map::feedback::order_message(result, None);
        far_build_result(&answer(accepted, refused, crew > 0, refusal));
    }
}

/// What became of the last orders. `refusal` explains the one answered last.
fn answer(accepted: usize, refused: usize, crewed: bool, refusal: &str) -> String {
    if accepted == 0 {
        return refusal.to_owned();
    }
    let orders = if accepted == 1 { "order" } else { "orders" };
    let refused = match refused {
        0 => String::new(),
        n => format!(" {n} refused."),
    };
    let crew = if crewed {
        "The selected builders are on their way."
    } else {
        "Nearby villagers or the province's Vassal build. Select villagers first to send them."
    };
    format!("Accepted {accepted} building {orders}.{refused} {crew}")
}

pub(crate) fn connection_reset(client: &mut Client) {
    client.village.unsent_camp.clear();
    if !client.village.pending_far_builds.is_empty() {
        client.village.pending_far_builds.clear();
        client.village.far_builds_answered = [0; 2];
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
    let Some(aim) = client.pointer.and_then(|p| fields::aim(client, p)) else {
        return;
    };
    let fields::Aim { at, beside } = aim;
    if client.village.compound.is_some() {
        let plan = compound::plan(client, at);
        let valid = !plan.sites.is_empty();
        let footprints = plan.sites.iter().filter_map(compound::footprint);
        draw(client, valid, footprints, &compound::describe(&plan));
        return;
    }
    let tiles = tiles(client, at).unwrap_or_default();
    let span = Span::new(client, kind, &tiles);
    let valid = span.valid();
    let skipping = valid && span.laid() < tiles.len();
    let reason = if beside == Some(fields::Beside::Full) {
        "No room is left for a farm around this building"
    } else if beside == Some(fields::Beside::Unknown) {
        "The ground around this building is not loaded or not explored yet"
    } else if beside.is_some() && valid {
        "Click to lay the farm here · the next one follows while Shift is held"
    } else if kind == BuildingKind::Farm && valid {
        "Click to place a foundation · hold Shift over a Town Center or Mill to lay farms around it"
    } else if skipping {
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
    // For the pieces of a line that will be laid.
    let shown = tiles.iter().zip(&span.fits);
    let shown = shown.filter(|(_, fits)| !skipping || **fits);
    let footprints = shown.map(|(&tile, _)| footprint(client, kind, tile));
    draw(client, valid, footprints, reason);
}

/// One diamond for each footprint.
fn draw(client: &Client, valid: bool, footprints: impl Iterator<Item = TileRect>, reason: &str) {
    let scale = f64::from(client.canvas.client_width()) / f64::from(client.canvas.width());
    let mut values = vec![f64::from(u8::from(valid))];
    for r in footprints {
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
    // A farm beside a depot is chosen from all the ground around it.
    let footprints: Vec<_> = if client.village.compound.is_some() {
        let sites = compound::sites(client, at);
        sites.iter().filter_map(compound::footprint).collect()
    } else if let Some(ground) = fields::ground(client) {
        vec![ground]
    } else {
        let tiles = tiles(client, at).unwrap_or_default();
        let tiles = tiles.into_iter();
        tiles.map(|tile| footprint(client, kind, tile)).collect()
    };
    let mut chunks = std::collections::BTreeSet::new();
    for r in footprints {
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

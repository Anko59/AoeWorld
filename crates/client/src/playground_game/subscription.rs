//! Plan view changes once and send them from a separate browser task.
use super::*;

const SUBSCRIBE_INTERVAL_MS: f64 = 150.0;
const SUBSCRIBE_RETRY_MS: f64 = 1_100.0;

fn requested_region(client: &Client) -> TileRect {
    let whole = map::terrain_visible_tiles(client);
    let visible = if unit_zoom(client) {
        map::heights::subscription_tiles(client, whole)
    } else {
        whole
    };
    let width = visible
        .width()
        .clamp(1, aoe_protocol::MAX_SUBSCRIPTION_TILES);
    let height = visible
        .height()
        .clamp(1, aoe_protocol::MAX_SUBSCRIPTION_TILES);
    TileRect::from_xywh(
        visible.min.x + (visible.width() - width) / 2,
        visible.min.y + (visible.height() - height) / 2,
        width,
        height,
    )
    .clamp(client.config.width_tiles, client.config.height_tiles)
}

fn unit_zoom(client: &Client) -> bool {
    crate::strategic::lod_for_viewport(client.camera.zoom, client.camera.viewport)
        == crate::strategic::Lod::Sprites
}

// Without fog the server streams sites by region. Sending a request does
// not replace the previous camera's sites until its reply is applied.
pub(super) fn buildings_cover_view(client: &Client) -> bool {
    !client.fog.disabled()
        || client
            .streamed_region
            .is_none_or(|held| camera_demand::contains(held, requested_region(client)))
}

pub(super) fn subscribed_to_view(client: &Client) -> bool {
    client.sent_unit_zoom == unit_zoom(client)
        && client
            .sent_region
            .is_some_and(|sent| camera_demand::contains(sent, requested_region(client)))
}

pub(super) fn reset(client: &mut Client) {
    client.sent_region = None;
    client.subscription_guard = true;
    client.subscribe_after = 0.0;
}

pub(super) fn retry_refused_view(client: &mut Client, time: f64) {
    client.sent_region = None;
    client.subscribe_after = time + SUBSCRIBE_RETRY_MS;
}

pub(super) fn refuse_over_limit(client: &mut Client, revision: u64) {
    if client.asked != revision || client.sent_region.is_none() {
        return;
    }
    if client.subscription_guard {
        // The server knows about units outside our last snapshot. After a
        // refusal, keep camera requests lean for the rest of this connection.
        client.subscription_guard = false;
        client.sent_region = None;
    } else {
        retry_refused_view(client, now());
    }
}

/// The men of the view `revision` have arrived, which need not be the one last
/// asked for. Until then `units` holds those of the region before it, and the
/// far view counts the rest by map cell.
pub(in super::super) fn received(client: &mut Client, revision: u64) {
    client.asked_regions = client.asked_regions.split_off(&revision);
    client.streamed_region = client.asked_regions.get(&revision).copied();
    client.village.forces_due.set(true);
}

// A kingdom view can show several times the wire limit. Replacing the
// entire snapshot on every small pan stalls drawing and discards deltas.
// Keep receiving the live stream around the centre until the pan stops,
// the central 128 tiles leave it or another 300 ms have elapsed. Capture
// readiness still requires the exact requested view.
pub(super) fn needs_subscription(client: &Client, time: f64) -> bool {
    if time < client.subscribe_after {
        return false;
    }
    if subscribed_to_view(client) {
        // After the terrain arrives or the player zooms in, shed an old
        // oversized subscription once. Ordinary pans keep their guard band.
        if !client.sent_unit_zoom
            || time < client.subscribe_after + 750.0
            || client.terrain_ahead != client.camera.center
        {
            return false;
        }
        let visible = requested_region(client);
        let side = visible.width().max(visible.height());
        return client
            .sent_region
            .is_some_and(|sent| sent.width().max(sent.height()) > side + (side / 2).max(20));
    }
    if client.sent_unit_zoom
        || client.terrain_ahead == client.camera.center
        || time >= client.subscribe_after + 300.0
        || crate::strategic::lod_for_viewport(client.camera.zoom, client.camera.viewport)
            != crate::strategic::Lod::Map
    {
        return true;
    }
    let Some(sent) = client.sent_region else {
        return true;
    };
    let requested = requested_region(client);
    let side = aoe_protocol::MAX_SUBSCRIPTION_TILES;
    let margin = (side - 128) / 2;
    sent.width() != side
        || sent.height() != side
        || requested.width() != side
        || requested.height() != side
        || (sent.min.x - requested.min.x).abs() > margin
        || (sent.min.y - requested.min.y).abs() > margin
}

pub(super) fn subscription_due(client: &Client) -> bool {
    client.primary.is_some()
        && client
            .socket
            .as_ref()
            .is_some_and(|s| s.ready_state() == WebSocket::OPEN)
        && needs_subscription(client, now())
}

pub(super) fn request_bounds(client: &Client) -> TileRect {
    let visible = requested_region(client);
    if client.subscription_guard {
        camera_demand::guarded_subscription(
            visible,
            [client.config.width_tiles, client.config.height_tiles],
        )
    } else {
        visible
    }
}

pub(super) fn subscribe(client: &mut Client) {
    #[cfg(feature = "frame-bench")]
    let _subscription = perf::Scope::new(42);
    if !subscription_due(client) {
        return;
    }
    let region = request_bounds(client);
    let unit_zoom = unit_zoom(client);
    client.asked = client.asked.max(client.revision).saturating_add(1);
    let message = GameplayClientMessage::Subscribe {
        revision: client.asked,
        region,
        unit_zoom,
    };
    if let Ok(bytes) = encode_gameplay_client(&message)
        && network::send(client, &bytes)
    {
        client.sent_region = Some(region);
        client.asked_regions.insert(client.asked, region);
        client.sent_unit_zoom = unit_zoom;
        // Leave headroom below the server's rolling ten-per-second window.
        client.subscribe_after = now() + SUBSCRIBE_INTERVAL_MS;
    }
}

//! Client presentation policy; it never changes authoritative simulation state.
#[cfg(test)]
mod tests;

/// Strategic places are living buildings. A foundation is drawn too, as a plain
/// marker without a progress bar, so a planned base can be seen from afar.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn far_building_visible(hp: u16, _state: aoe_protocol::ConstructionState) -> bool {
    hp > 0
}

/// Roads and bridges draw as crossings only once finished; their foundations
/// stay plain markers like every other foundation.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn far_crossing_visible(hp: u16, state: aoe_protocol::ConstructionState) -> bool {
    far_building_visible(hp, state) && state == aoe_protocol::ConstructionState::Complete
}

/// Crossing kind occupies the low byte. Bit 8 marks the viewer's roads.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn road_tag(owned: bool) -> f64 {
    let kind = aoe_protocol::BuildingKind::Road as u8;
    f64::from(u16::from(kind) | (u16::from(owned) << 8))
}

/// The palette repeats after 104 players. Keep the seat above the RGB bits
/// so neighbours never lose their shared border. All 40 bits are exact in JS.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn holding_key(seat: aoe_core::PlayerId, [r, g, b]: [u8; 3]) -> f64 {
    f64::from(seat.0) * 16_777_216.0 + f64::from(u32::from_be_bytes([0, r, g, b]))
}

/// Publish straight runs of the same deck tiles used in the near view.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn append_bridge_crossings(crossings: &mut Vec<f64>, span: aoe_core::BridgeSpan) {
    use aoe_core::TileCoord;
    use aoe_protocol::BuildingKind;

    let mut deck = span.tiles().into_iter();
    let Some(first) = deck.next() else {
        return;
    };
    let mut push_run = |from: TileCoord, to: TileCoord| {
        crossings.extend([
            f64::from(from.x) + 0.5,
            f64::from(from.y) + 0.5,
            f64::from(to.x) + 0.5,
            f64::from(to.y) + 0.5,
            f64::from(BuildingKind::Bridge as u8),
        ]);
    };
    let mut from = first;
    let mut previous = first;
    let mut direction = None;
    for tile in deck {
        let step = (tile.x - previous.x, tile.y - previous.y);
        if direction.is_some_and(|direction| direction != step) {
            push_run(from, previous);
            from = previous;
        }
        previous = tile;
        direction = Some(step);
    }
    if from != previous {
        push_run(from, previous);
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) mod areas;
#[cfg(any(target_arch = "wasm32", test))]
mod combat;
#[cfg(target_arch = "wasm32")]
pub(crate) use combat::{TRADING_BLOWS, trading_blows};
#[cfg(any(target_arch = "wasm32", test))]
mod armies;
#[cfg(target_arch = "wasm32")]
pub(crate) use armies::ArmyKinds;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Lod {
    Sprites,
    Markers,
    Map,
}

pub fn lod(zoom: f64) -> Lod {
    // Keep the tile grid readable at the ordinary 1500-delta zoom (~10.54%).
    // The viewport-scaled cutoff still bounds detailed terrain on large canvases.
    if zoom >= 0.1 {
        Lod::Sprites
    } else if zoom >= 0.03125 {
        Lod::Markers
    } else {
        Lod::Map
    }
}

/// Keep the detailed tile area bounded even on large backing canvases.
pub fn lod_for_viewport(zoom: f64, viewport: [f64; 2]) -> Lod {
    lod(zoom / viewport_scale(viewport))
}

fn viewport_scale(viewport: [f64; 2]) -> f64 {
    (viewport[0] * viewport[1] / (1280.0 * 720.0))
        .sqrt()
        .max(1.0)
}

/// A cluster opens the marker view; a marker opens the detailed game view.
pub fn focus_zoom(zoom: f64, viewport: [f64; 2]) -> f64 {
    let target = match lod_for_viewport(zoom, viewport) {
        Lod::Map => 0.0625,
        Lod::Markers => 0.25,
        Lod::Sprites => return zoom,
    };
    (target * viewport_scale(viewport)).min(3.0)
}

/// Cells are world-relative, independent of the current terrain subscription.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn minimap_position(cell: u16, size: [i32; 2]) -> [f64; 2] {
    let [x, y] = cell.to_le_bytes();
    let center = |axis, tiles| (f64::from(axis) + 0.5) * f64::from(tiles) / 256.0;
    [center(x, size[0]), center(y, size[1])]
}

//! Paid intelligence is a map annotation, never a selectable actor.
use super::{Client, map, owner};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(inline_js = "
export function king_marks(rows) { window.aoeNavigation?.kings?.(rows); }
export function castle_quote(gold, targets) { window.aoeBuildings?.spies?.(gold, targets); }
")]
extern "C" {
    fn king_marks(rows: &[f64]);
    fn castle_quote(gold: u32, targets: &[u16]);
}

pub(super) fn markers(client: &Client, scale: f64) {
    let mut rows = Vec::new();
    if let Some(p) = client
        .village
        .players
        .iter()
        .find(|p| p.player == owner(client))
    {
        for &(realm, tile, alpha) in &p.spies.kings {
            let at = [f64::from(tile.x) + 0.5, f64::from(tile.y) + 0.5];
            let screen = map::screen_position(client, at);
            rows.extend([
                f64::from(realm.0),
                at[0],
                at[1],
                f64::from(alpha),
                screen.x * scale,
                screen.y * scale,
            ]);
        }
    }
    king_marks(&rows);
}

pub(in super::super) fn quote(player: Option<&aoe_protocol::GameplayPlayerState>) {
    if let Some(p) = player {
        let ids = p.spies.targets.iter().map(|p| p.0).collect::<Vec<_>>();
        castle_quote(p.spies.gold, &ids);
    } else {
        castle_quote(0, &[]);
    }
}

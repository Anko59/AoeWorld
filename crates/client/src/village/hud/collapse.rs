//! Finished buildings that fell since the last look, for their sound.
use super::{Client, building_actor_code, building_center, map};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(
    inline_js = "export function building_fell(kind, x, y) { window.aoeInterface?.fell(kind, x, y); }"
)]
extern "C" {
    fn building_fell(kind: f64, x: f64, y: f64);
}

/// Rubble begins with the tick that removed the building, so each falls once.
pub(super) fn tell(client: &Client, scale: [f64; 2]) {
    let told = client.village.collapses_told.replace(client.village.tick);
    for (building, life) in &client.village.rubble {
        if life.start > told && building.construction == aoe_protocol::ConstructionState::Complete {
            let point = map::screen_position(client, building_center(building));
            building_fell(
                building_actor_code(building.kind),
                point.x * scale[0],
                point.y * scale[1],
            );
        }
    }
}

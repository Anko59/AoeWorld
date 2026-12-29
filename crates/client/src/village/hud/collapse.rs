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
    let told = client.village.collapses_told.get();
    // What fell while the page was hidden is old news.
    let old = 5 * u64::from(client.config.tick_hz);
    let recent = client.village.tick.saturating_sub(old);
    for (building, life) in &client.village.rubble {
        // A fish trap without fish is taken up, not destroyed.
        let empty = building.kind == aoe_protocol::BuildingKind::FishTrap
            && building.food_remaining.is_none_or(|food| food == 0);
        let finished = building.construction == aoe_protocol::ConstructionState::Complete;
        if life.start <= told {
            continue;
        }
        // Not the current tick: a moved view may name it before its removals come.
        let last = client.village.collapses_told.get().max(life.start);
        client.village.collapses_told.set(last);
        if life.start >= recent && finished && !empty {
            let point = map::screen_position(client, building_center(building));
            building_fell(
                building_actor_code(building.kind),
                point.x * scale[0],
                point.y * scale[1],
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(target_arch = "wasm32")]
#[path = "web/replay.rs"]
mod replay;
#[cfg(target_arch = "wasm32")]
pub use replay::replay_hash;

#[cfg(target_arch = "wasm32")]
mod playground;

#[cfg(target_arch = "wasm32")]
mod game_assets;

#[cfg(target_arch = "wasm32")]
mod png_page;

#[cfg(target_arch = "wasm32")]
mod unit_visuals;

pub mod alerts;
pub mod fog;
pub mod resource_state;
pub mod strategic;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "playground_map/requests.rs"]
mod chunk_requests;

#[cfg(target_arch = "wasm32")]
#[path = "building_ui/mod.rs"]
pub mod building_ui;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "village/hud/visibility.rs"]
mod hud_visibility;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "village/hud/activity/mod.rs"]
mod kingdom_activity;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "game_assets/source_index.rs"]
mod asset_sources;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "playground_map/scene/culling.rs"]
mod scene_culling;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "playground_game/view.rs"]
mod camera_demand;

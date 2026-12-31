#[cfg(any(target_arch = "wasm32", test))]
mod ground_contact;

#[cfg(any(not(target_arch = "wasm32"), test, feature = "shader-source"))]
pub mod shader_data;

#[cfg(any(feature = "frame-bench", test))]
pub mod frame_cost;
mod player;
pub use aoe_core::{PLAYER_COLOURS, player_colour};
pub use player::SceneUnitVisual;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "playground/nature_art.rs"]
mod nature_art;

#[cfg(any(target_arch = "wasm32", test))]
#[path = "game_renderer/village/extents.rs"]
mod sprite_extents;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(target_arch = "wasm32")]
mod playground;

#[cfg(target_arch = "wasm32")]
pub use playground::{
    AtlasAddress, BuildingArt, BuildingDamage, BuildingPart, GAME_ATLAS_BYTES,
    GAME_ATLAS_PAGE_BYTES, GAME_ATLAS_PAGES, GAME_ATLAS_SIDE, GameArt, GameFrame,
    MAX_GAME_ATLAS_PAGES, NatureArt, PickMasks, SceneryArt, TerrainTopology, atlas_mask_page,
    atlas_pages, resource_frame_index,
};

#[cfg(target_arch = "wasm32")]
mod game_grid;
#[cfg(target_arch = "wasm32")]
mod game_renderer;
#[cfg(target_arch = "wasm32")]
mod surface_mesh;
#[cfg(target_arch = "wasm32")]
mod terrain;
#[cfg(target_arch = "wasm32")]
mod world_key_index;
#[cfg(target_arch = "wasm32")]
pub use game_renderer::{
    AtlasSourceCopy, AtlasUpload, GameRenderer, PresentedPicks, PresentedSprite, SceneCamera,
    SceneDecoration, SceneLight, SceneResource, SceneTerrain, SceneTerrainAppearance,
    SceneTerrainSurface, SceneUnit, SceneUnitKind, actor_frame_index, apply_building_foundations,
    environment_scenery_units, resource_sprite_bounds, scene_building_hit, scene_building_top,
    scene_building_visible, scene_native_frames, scene_native_prefetch, scene_native_substitutes,
    scene_resource_animation_frame, scene_resource_frame, scene_resource_native_frames,
    scene_resource_pick, scene_resource_presentation, scene_roof_flag, scene_unit_animates,
    scene_unit_bounds, scene_unit_depth, scene_unit_render_key,
};
#[cfg(target_arch = "wasm32")]
pub use surface_mesh::{
    GroundPatch, PreparedTerrain, ProjectedSurfaceTriangle, SceneGround, chunk_surface_halo,
    chunk_surface_triangles, cliff_face_in_front, ground_colour_streams, pick_surface_point,
    projected_surface_triangles, sample_surface_height, scene_cliff_native_frames,
    scene_terrain_frames, surface_depth_at, surface_hit_at, terrain_directory_rows,
    write_terrain_directory, write_terrain_directory_page,
};
#[cfg(target_arch = "wasm32")]
pub use world_key_index::WorldKeyIndex;

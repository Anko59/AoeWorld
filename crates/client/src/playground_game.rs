use crate::camera_demand::{self, LandscapeCover, PanMotion};
use aoe_core::{Camera, EntityId, ScreenPoint, TileRect, WorldConfig};
use aoe_protocol::{
    GAMEPLAY_VERSION, GameplayClientMessage, GameplayUnitState, ResumeToken, encode_gameplay_client,
};
use aoe_rendering::{GameArt, GameRenderer, SceneCamera};
use map::{CachedChunk, ChunkTable, state::Drag, ui::set_text};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use web_sys::{Document, HtmlCanvasElement, WebSocket};

#[wasm_bindgen(inline_js = "
export function schedule_game_frame(callback, delay) {
    if (window.aoeClientHealth?.frame() === false) return;
    if (delay === 0) requestAnimationFrame(callback);
    else setTimeout(() => requestAnimationFrame(callback), delay);
}")]
extern "C" {
    fn schedule_game_frame(callback: &js_sys::Function, delay: i32);
}

#[path = "playground_controls/capture.rs"]
mod capture;
#[path = "playground_controls.rs"]
mod controls;
#[path = "playground_game/everything.rs"]
mod everything;
#[path = "playground_fixture.rs"]
mod fixture;
#[path = "playground_init.rs"]
mod init;
#[path = "playground_map.rs"]
mod map;
#[path = "playground_game/memory.rs"]
mod memory;
#[path = "playground_game/network.rs"]
mod network;
#[path = "playground_game/perf.rs"]
mod perf;
#[path = "playground_game/subscription.rs"]
mod subscription;
use subscription::{retry_refused_view, subscribe, subscribed_to_view, subscription_due};
#[path = "playground_game/recovery.rs"]
mod recovery;
#[path = "playground_status.rs"]
mod status;
#[path = "playground_storage.rs"]
mod storage;
#[path = "playground_game/strategic.rs"]
pub(super) mod strategic;
#[path = "village/mod.rs"]
mod village;
use network::connect;

type ActorExtents = ([[f64; 2]; 2], Vec<[f64; 2]>);

pub(super) struct Client {
    pub document: Document,
    pub canvas: HtmlCanvasElement,
    pub renderer: GameRenderer,
    pub art: GameArt,
    pub scene_actor_extents: Option<ActorExtents>,
    pub native: Option<crate::game_assets::NativeFrames>,
    pub team_colour: [u8; 3],
    pub socket: Option<WebSocket>,
    connection_callbacks: Option<network::ConnectionCallbacks>,
    pub connection_id: u64,
    pub camera: Camera,
    pub landscape_cover: LandscapeCover,
    pub capture: capture::Capture,
    pub config: WorldConfig,
    pub primary: Option<EntityId>,
    pub map_content_hash: Option<[u8; 32]>,
    pub surface_fixture: bool,
    pub focus_map_hash: Option<[u8; 32]>,
    pub resources: crate::resource_state::ResourceStateCache,
    pub fog: crate::fog::Fog,
    pub terrain_scene: RefCell<Option<Rc<map::scene::PreparedScene>>>,
    terrain_patches: map::scene::PatchCache,
    pub pan_motion: PanMotion,
    pub terrain_ahead: [f64; 2],
    pub rendered_frame: map::render_cache::RenderFrameCache<map::scene::PreparedScene>,
    pub terrain_chunks: ChunkTable<CachedChunk>,
    pub terrain_height_bounds: Option<(i16, i16)>,
    pub terrain_bounds: map::heights::MapHeightBounds,
    pub terrain_resident_height_bounds: Option<(i16, i16)>,
    pub terrain_requests: crate::chunk_requests::RequestWindow<Option<web_sys::AbortController>>,
    pub token: Option<ResumeToken>,
    /// The view held, whose messages apply, and the newest one asked for.
    pub revision: u64,
    pub asked: u64,
    pub sent_region: Option<TileRect>,
    /// The regions asked for, by view, and the one whose men `units` holds.
    pub asked_regions: BTreeMap<u64, TileRect>,
    pub streamed_region: Option<TileRect>,
    pub subscription_guard: bool,
    /// Whether the last sent view drew single units (`Subscribe::unit_zoom`).
    pub sent_unit_zoom: bool,
    pub watching: everything::Watching,
    pub subscribe_after: f64,
    pub next_sequence: u64,
    pub order_feedback: map::feedback::OrderFeedback,
    pub units: BTreeMap<EntityId, GameplayUnitState>,
    pub presentation: map::presentation::Presentation,
    pub selected: village::selection::Selection,
    pub village: village::Village,
    pub grid: bool,
    pub hover_mode: u8,
    pub drag: Option<Drag>,
    /// CSS dimensions captured before HUD writes, refreshed on pointer events too.
    pub css_viewport: [i32; 2],
    pub pointer: Option<ScreenPoint>,
    pub last_frame: f64,
    pub status: String,
    /// Kept across reconnect attempts until a new Welcome or user order.
    pub last_error: Option<String>,
}

pub(super) fn now() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}

/// Share this layout snapshot through the frame, including after HUD writes.
pub(super) fn resize(client: &mut Client) -> [i32; 2] {
    let css = [client.canvas.client_width(), client.canvas.client_height()];
    client.css_viewport = css;
    let [width, height] = css.map(|size| f64::from(size.max(1)));
    let ratio = web_sys::window().map_or(1.0, |window| window.device_pixel_ratio());
    let backing = controls::backing_size(width, height, ratio);
    let viewport = [f64::from(backing[0]), f64::from(backing[1])];
    let changed = client.canvas.width() != backing[0]
        || client.canvas.height() != backing[1]
        || client.camera.viewport != viewport;
    if !matches!(&client.renderer, GameRenderer::WebGpu(_)) {
        if client.canvas.width() != backing[0] {
            client.canvas.set_width(backing[0]);
        }
        if client.canvas.height() != backing[1] {
            client.canvas.set_height(backing[1]);
        }
    }
    client.camera.viewport = viewport;
    if changed {
        client.renderer.resize(backing[0], backing[1]);
    }
    css
}

pub(super) fn position_at(client: &Client, id: EntityId) -> [f64; 2] {
    let Some(state) = client.units.get(&id) else {
        return [0.0, 0.0];
    };
    position_of(client, state)
}

/// A known state needs no second lookup to reuse its displayed world pose.
pub(super) fn position_of(client: &Client, state: &GameplayUnitState) -> [f64; 2] {
    client
        .rendered_frame
        .position(state.id)
        .unwrap_or_else(|| client.presentation.position(*state))
}

pub(super) fn remember(client: &mut Client, state: &GameplayUnitState, tick: u64) -> bool {
    if client.units.len() >= aoe_protocol::MAX_SUBSCRIBED_UNITS
        && !client.units.contains_key(&state.id)
    {
        return false;
    }
    let (owner, mine) = (village::owner(client), village::mine(client));
    client.village.remember_idle(mine, state);
    client.village.remember_prey(owner, state);
    let Client {
        units,
        presentation,
        ..
    } = client;
    presentation.remember(units.get(&state.id), state, tick);
    units.insert(state.id, *state);
    true
}

pub(super) fn reconnect(shared: Rc<RefCell<Client>>) {
    let _ = connect(shared);
}

pub(super) fn send_order(client: &mut Client, point: ScreenPoint, queued: bool) {
    village::orders::at_pointer(client, point, queued);
}

#[path = "playground_game/animation.rs"]
mod animation;
use animation::animate;

pub async fn initialize(document: Document) -> Result<(), JsValue> {
    init::initialize(document).await
}

#[cfg(test)]
#[path = "village/tests/orders.rs"]
mod village_order_tests;

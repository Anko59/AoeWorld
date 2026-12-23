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
    let owner = village::owner(client);
    client.village.remember_idle(owner, state);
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

fn animate(shared: Rc<RefCell<Client>>) -> Result<(), JsValue> {
    let callback = Rc::new(RefCell::new(None::<Closure<dyn FnMut(f64)>>));
    let next = callback.clone();
    let mut previous_yield_ms = 0;
    let subscription_client = Rc::downgrade(&shared);
    let subscription = Closure::<dyn FnMut()>::new(move || {
        if let Some(client) = subscription_client.upgrade() {
            subscribe(&mut client.borrow_mut());
        }
    });
    *callback.borrow_mut() = Some(Closure::new(move |time: f64| {
        perf::perf_mark(0);
        #[cfg(feature = "frame-bench")]
        let _frame = perf::Scope::new(41);
        let mut client = shared.borrow_mut();
        if let Err(error) = recovery::check(&client.renderer) {
            if !matches!(
                recovery::restart(&client.renderer, Some(client.camera), &error),
                Ok(true)
            ) {
                recovery::graphics_failure(&error);
            }
            return;
        }
        let update = perf::Scope::stage(0);
        let css = resize(&mut client);
        let pixel_scale = f64::from(client.canvas.width()) / f64::from(css[0].max(1));
        let last = client.last_frame;
        let frame_interval_ms = if last == 0.0 { 16.0 } else { time - last };
        let delta_ms = frame_interval_ms.clamp(0.0, 100.0);
        client.last_frame = time;
        client.resources.expire_effects(time);
        controls::edge_pan(&mut client, delta_ms, pixel_scale);
        everything::follow(&mut client, delta_ms);
        let center = client.camera.center;
        client.terrain_ahead = client.pan_motion.observe(center, time);
        #[cfg(feature = "frame-bench")]
        let terrain = perf::Scope::stage(3);
        map::scene::advance_terrain(&mut client);
        #[cfg(feature = "frame-bench")]
        drop(terrain);
        client.capture.current_view = false;
        let canvas = matches!(&client.renderer, GameRenderer::Canvas { .. });
        drop(update);
        let interpolation = perf::Scope::stage(1);
        client.presentation.advance(time, canvas);
        drop(interpolation);
        // Keep input, networking and the HUD live while the overview covers the scene.
        let draw = perf::Scope::new(2);
        let mut native_requests = Vec::new();
        let backlogged =
            matches!(&client.renderer, GameRenderer::WebGl(gl) if gl.frame_backlogged());
        let detailed_view =
            !controls::navigation::overview_active() && !strategic::render(&mut client);
        let chunks = map::heights::settle_counts(&mut client);
        let terrain_pending = chunks.pending != 0;
        if !detailed_view && let Some(native) = &mut client.native {
            native.suspend();
        }
        let scene = if detailed_view
            && !backlogged
            && !client.landscape_cover.waits_for_terrain(terrain_pending)
        {
            #[cfg(feature = "frame-bench")]
            let _terrain = perf::Scope::stage(3);
            map::scene::prepare_frame(&client)
        } else {
            None
        };
        let ground_missing = terrain_pending
            && scene.as_ref().map_or_else(
                || !client.rendered_frame.has_frame(),
                |scene| scene.triangles.is_empty(),
            );
        #[cfg(feature = "frame-bench")]
        if detailed_view {
            if backlogged {
                perf::perf_mark(60);
            } else if scene.is_none() || ground_missing {
                perf::perf_mark(61);
            }
        }
        if let Some(scene) = scene.filter(|_| !ground_missing) {
            let live = client
                .presentation
                .live_tick(time)
                .unwrap_or(client.village.tick as f64);
            {
                let client = &mut *client;
                let clocks = client
                    .village
                    .destruction_times(live, client.config.tick_hz);
                client.art.set_building_clocks(clocks);
            }
            let interpolation = perf::Scope::stage(1);
            let lead = map::render_cache::lead_center(&mut client);
            let (units, ahead) = map::scene::gather(&client, &scene, lead);
            drop(interpolation);
            let culling = perf::Scope::stage(2);
            let camera = SceneCamera {
                center: client.camera.center,
                zoom: client.camera.zoom,
                viewport: client.camera.viewport,
                focus_elevation_meters: client.camera.focus_elevation_meters,
            };
            let resources = map::scene_resources_for(&client, &scene);
            let mut required =
                aoe_rendering::scene_native_frames(&client.art, &units, camera, time as usize);
            #[cfg(feature = "frame-bench")]
            let terrain_plan = perf::Scope::stage(3);
            required.extend(scene.terrain_plan(&mut client.art).required());
            #[cfg(feature = "frame-bench")]
            drop(terrain_plan);
            required.extend(aoe_rendering::scene_resource_native_frames(
                &client.art,
                &resources,
                camera,
                time as usize,
            ));
            let substitutes = aoe_rendering::scene_native_substitutes(
                &client.art,
                &units,
                &resources,
                camera,
                time as usize,
            );
            let coverage = map::render_cache::NativeCoverage::new(&client.art, &substitutes);
            let cold = coverage.prioritize(&mut required);
            // Optional animation cells can stream after the first populated frame.
            let (transient, mut prefetch) = if client.rendered_frame.prefetch_ready() {
                aoe_rendering::scene_native_prefetch(&client.art, &units, camera, time as usize)
            } else {
                (Vec::new(), Vec::new())
            };
            map::render_cache::lead(&client, &ahead, camera, &mut required, cold, &mut prefetch);
            coverage.admit_transients(&client.art, &mut required, cold, transient);
            drop(culling);
            #[cfg(feature = "frame-bench")]
            let streaming_detail = perf::Scope::new(55);
            let streaming = perf::Scope::stage(0);
            let Client {
                native,
                art,
                renderer,
                rendered_frame,
                ..
            } = &mut *client;
            if let Some(native) = native {
                match native.update(&required, &prefetch, &coverage.keep, art, renderer) {
                    Ok((changed, requests)) => {
                        native_requests = requests;
                        if changed {
                            rendered_frame.invalidate();
                        }
                    }
                    Err(error) => {
                        web_sys::console::error_1(&error);
                        client.status = "Native art unavailable".to_owned();
                    }
                }
            }
            drop(streaming);
            #[cfg(feature = "frame-bench")]
            drop(streaming_detail);
            let grid = client.grid;
            let animation = time as usize;
            // The tail has protected substitutes or is nonblocking.
            let asset_ready = coverage.ready(&client.art, &required[..cold])
                && client.native.as_ref().is_none_or(|native| native.ready());
            #[cfg(feature = "frame-bench")]
            if !asset_ready {
                perf::perf_mark(63);
            }
            let result = if asset_ready {
                map::render_cache::render_if_changed(
                    &mut client,
                    &scene,
                    &units,
                    &resources,
                    camera,
                    animation,
                    grid,
                )
            } else if client.selected.units.is_empty() && client.selected.building_id.is_none() {
                map::render_cache::repaint_cleared_selection(&mut client)
            } else {
                Ok(false)
            };
            match result {
                Ok(true) => {
                    let substitutes = aoe_rendering::scene_native_substitutes(
                        &client.art,
                        &units,
                        &resources,
                        camera,
                        animation,
                    );
                    let mut used =
                        map::render_cache::NativeCoverage::new(&client.art, &substitutes).keep;
                    used.extend(required.iter().copied().filter(|&id| {
                        client
                            .art
                            .resident
                            .get(id as usize - 1)
                            .is_some_and(Option::is_some)
                    }));
                    if let Some(native) = &mut client.native {
                        native.pin_presented(&used);
                    }
                }
                Ok(false) => {}
                Err(error) => {
                    if !matches!(
                        recovery::restart(&client.renderer, Some(client.camera), &error),
                        Ok(true)
                    ) {
                        recovery::graphics_failure(&error);
                    }
                    return;
                }
            }
        }
        if detailed_view {
            let presented = client.capture.current_view;
            client.landscape_cover = client
                .landscape_cover
                .after_detail_frame(presented, ground_missing);
            if client.landscape_cover.visible() {
                strategic::preview(&client);
            } else if presented {
                strategic::present();
            }
        }
        drop(draw);
        let ui_stage = perf::Scope::stage(5);
        let ui = perf::Scope::new(3);
        controls::navigation::present(&client, pixel_scale);
        village::waypoints::present(&client, css[0]);
        if time - client.village.last_hud >= 250.0 {
            controls::groups::update(&client);
            client.village.last_hud = time;
            status::update(&client);
            village::hud::update(&client, css);
        }
        crate::web::numeric::set_coordinates(
            &client.document,
            client.camera.center[0],
            client.camera.center[1],
        );
        capture::update(&mut client, chunks);
        drop(ui);
        drop(ui_stage);
        let [x, y] = client.camera.center;
        let report_due = perf::perf_view(x, y);
        let surface_fixture = client.surface_fixture;
        if subscription_due(&client)
            && let Some(window) = web_sys::window()
        {
            // A view change is sent in its own event-loop turn. The WebSocket
            // response can apply only after this animation callback returns.
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                subscription.as_ref().unchecked_ref(),
                0,
            );
        }
        drop(client);
        for request in native_requests {
            request.spawn();
        }
        if !surface_fixture {
            map::request_visible(shared.clone());
        }
        perf::perf_mark(21);
        if report_due {
            perf::publish(&shared.borrow());
        }
        if let Some(cb) = next.borrow().as_ref() {
            // Compositing can delay frame dispatch even when this callback is
            // cheap. Give input and WebSocket tasks a bounded window to run
            // before asking for more rendering work. Exclude our own delay.
            let busy_ms = (now() - time).max(frame_interval_ms - f64::from(previous_yield_ms));
            let yield_ms = if busy_ms >= 50.0 {
                (busy_ms / 8.0).clamp(16.0, 100.0) as i32
            } else {
                0
            };
            previous_yield_ms = yield_ms;
            schedule_game_frame(cb.as_ref().unchecked_ref(), yield_ms);
        }
    }));
    web_sys::window()
        .ok_or("No window")?
        .request_animation_frame(
            callback
                .borrow()
                .as_ref()
                .ok_or("No animation callback")?
                .as_ref()
                .unchecked_ref(),
        )?;
    Ok(())
}

pub async fn initialize(document: Document) -> Result<(), JsValue> {
    init::initialize(document).await
}

#[cfg(test)]
#[path = "village/tests/orders.rs"]
mod village_order_tests;

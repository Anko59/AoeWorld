//! One presentation turn on the browser frame clock.
use super::*;
pub(super) fn animate(shared: Rc<RefCell<Client>>) -> Result<(), JsValue> {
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
        let frame_interval_ms = if client.last_frame == 0.0 {
            16.0
        } else {
            time - client.last_frame
        };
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
        super::village::diplomacy::deals::place_marks(&client);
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
            let result = if asset_ready && subscription::buildings_cover_view(&client) {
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
        let due = refresh(&mut client.village, time, frame_interval_ms);
        if due.actors {
            controls::groups::update(&client);
            status::update(&client);
        }
        if due.markers {
            strategic::refresh_ground(&mut client);
        }
        if due.actors && due.markers {
            village::hud::update(&client, css);
        } else {
            if due.actors {
                village::hud::actors(&client, css);
            }
            if due.markers {
                village::hud::markers(&client, css);
            }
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
            // Exclude our own delay.
            let interval_ms = frame_interval_ms - f64::from(previous_yield_ms);
            let yield_ms = yield_after(now() - time, interval_ms);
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

/// Compositing can delay frame dispatch even when the callback is cheap. Gives
/// input and WebSocket tasks a bounded window to run before more rendering
/// work. One missed beat of a slow screen (50 ms at 40 Hz) is no such delay:
/// a pause after it would only make the next picture late as well.
fn yield_after(callback_ms: f64, interval_ms: f64) -> i32 {
    if callback_ms < 50.0 && interval_ms < 100.0 {
        return 0;
    }
    (callback_ms.max(interval_ms) / 8.0).clamp(16.0, 100.0) as i32
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Refresh {
    actors: bool,
    markers: bool,
}

/// On first paint, an explicit refresh or returning from a suspended tab,
/// publish the whole HUD. Otherwise aim for half a period between the panel
/// and the map. Slow frames must never halve the map's refresh rate.
fn refresh(village: &mut village::Village, time: f64, frame_ms: f64) -> Refresh {
    let elapsed = time - village.last_hud;
    let complete = village.next_markers <= 0. || elapsed >= 500.;
    let actors = complete || elapsed >= 250.;
    if actors {
        village.last_hud = time;
    }
    let late = time - village.next_markers;
    let markers = complete || late >= 80. || (late >= 0. && (!actors || frame_ms >= 80.));
    if markers {
        village.next_markers = time + if complete { 375. } else { 250. };
    }
    Refresh { actors, markers }
}

#[path = "animation/tests.rs"]
#[cfg(test)]
mod tests;

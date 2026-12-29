//! Camera links and cheap presentation evidence, independent of gameplay authority.
use super::{Client, map};
use aoe_core::{Camera, ScreenPoint};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

pub(crate) struct Fragment(pub [f64; 4]);

impl Fragment {
    pub(super) fn has_camera(&self) -> bool {
        self.0[..3].iter().any(|value| value.is_finite())
    }

    pub fn renderer(&self) -> Option<&'static str> {
        match self.0[3] as u32 {
            1 => Some("webgpu"),
            2 => Some("webgl2"),
            3 => Some("canvas"),
            _ => None,
        }
    }

    pub fn apply(&self, mut camera: Camera) -> Camera {
        if !self.has_camera() {
            return camera;
        }
        if self.0[2].is_finite() {
            camera = camera.zoom_around(
                ScreenPoint {
                    x: camera.viewport[0] / 2.0,
                    y: camera.viewport[1] / 2.0,
                },
                self.0[2],
            );
        }
        for axis in 0..2 {
            if self.0[axis].is_finite() {
                camera.center[axis] = self.0[axis];
            }
        }
        camera
    }

    pub(super) fn navigate(&self, client: &mut Client) {
        if !self.has_camera() {
            return;
        }
        let camera = self.apply(client.camera);
        if camera != client.camera
            || client
                .rendered_frame
                .view()
                .is_some_and(|(shown, _)| shown != camera)
        {
            // Until the destination draws, neither sprites nor projected terrain
            // from the previous view can answer clicks at the new camera.
            client.rendered_frame.clear();
            client.terrain_scene.get_mut().take();
            client.capture.current_view = false;
        }
        client.camera.zoom = camera.zoom;
        // Reuse minimap centering, including its deferred terrain altitude focus.
        map::center_on_world(client, camera.center);
        // A camera link explicitly requests capture of a new view. Its own
        // snapshot must arrive before publishing it as painted.
        client.sent_region = None;
        client.pointer = None;
    }
}

pub(super) fn current() -> Fragment {
    let mut values = [f64::NAN, f64::NAN, f64::NAN, 0.0];
    super::controls::navigation::camera_fragment(&mut values);
    Fragment(values)
}

pub(super) fn install(shared: Rc<RefCell<Client>>) -> Result<(), JsValue> {
    current().navigate(&mut shared.borrow_mut());
    let callback = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        current().navigate(&mut shared.borrow_mut());
    });
    web_sys::window()
        .ok_or("No window")?
        .add_event_listener_with_callback("hashchange", callback.as_ref().unchecked_ref())?;
    callback.forget();
    Ok(())
}

pub(super) fn world_received(client: &mut Client, map_changed: bool) {
    if !client.capture.world_known || map_changed {
        // Reapply the requested view for a new world; reconnects preserve panning.
        current().navigate(client);
    }
    client.capture.world_known = true;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChunkCounts {
    pub pending: usize,
    pub failed: usize,
}

impl ChunkCounts {
    pub fn for_visible(
        visible: &[(i32, i32)],
        resident: impl Fn(&(i32, i32)) -> bool,
        failures: &[(i32, i32)],
    ) -> Self {
        let mut counts = Self::default();
        for coordinate in visible {
            if resident(coordinate) {
                continue;
            }
            if failures.contains(coordinate) {
                counts.failed += 1;
            } else {
                counts.pending += 1;
            }
        }
        counts
    }
}

/// What a painted view was made of. While these hold, its picture is the view.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PaintedView {
    camera: Camera,
    /// Ground that arrives later is not in the picture until it is drawn again.
    ground: ChunkCounts,
    snapshot: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Capture {
    painted: Option<PaintedView>,
    world_known: bool,
    // Only the current, bounded visible demand survives settle_counts pruning.
    pub failures: Vec<(i32, i32)>,
    pub frame: u64,
    /// This animation frame drew the view, or found it unchanged.
    pub current_view: bool,
    pub snapshot_revision: Option<u64>,
}

impl Capture {
    pub fn chunk_received(&mut self, coordinate: (i32, i32), failed: bool) {
        if !failed {
            self.failures.retain(|key| *key != coordinate);
        } else if !self.failures.contains(&coordinate) {
            self.failures.push(coordinate);
        }
    }
}

/// A frame that is skipped, because the graphics card is behind or pictures are
/// loading, leaves the last picture on screen: the view stays painted.
fn view_painted(client: &mut Client, ground: ChunkCounts) -> bool {
    let view = PaintedView {
        camera: client.camera,
        ground,
        snapshot: client.capture.snapshot_revision,
    };
    if client.capture.current_view {
        client.capture.painted = Some(view);
        return true;
    }
    client.capture.painted == Some(view)
        && client.rendered_frame.has_frame()
        && !super::controls::navigation::overview_active()
}

pub(super) fn update(client: &mut Client, counts: ChunkCounts) {
    let painted = view_painted(client, counts)
        && client.capture.snapshot_revision == Some(client.asked)
        && super::subscribed_to_view(client);
    super::controls::navigation::capture_update(
        &client.canvas,
        counts.pending,
        counts.failed,
        client.capture.frame,
        painted,
        client.village.tick,
        if client.capture.current_view && painted {
            client.last_frame
        } else {
            -1.0
        },
    );
}

use super::*;
use aoe_rendering::{PresentedSprite, SceneUnit};
use std::cell::OnceCell;

/// The HUD can expose an entity before its first draw. Resolve all layers of
/// one ID together so a transparent presented pixel never gets a second try
/// against a newly prepared rectangle.
pub(super) struct Bodies<'a> {
    client: &'a Client,
    pub scene: std::rc::Rc<map::scene::PreparedScene>,
    pending: OnceCell<Vec<SceneUnit>>,
    pub camera: aoe_core::Camera,
}

impl<'a> Bodies<'a> {
    pub fn new(client: &'a Client) -> Self {
        // A skipped pan leaves both terrain and actors under the old camera.
        let (camera, scene) = client
            .rendered_frame
            .view()
            .map(|(camera, scene)| (camera, scene.clone()))
            .unwrap_or_else(|| (client.camera, map::scene::prepare(client)));
        Self {
            client,
            scene,
            camera,
            pending: OnceCell::new(),
        }
    }

    pub fn projection(&self) -> SceneCamera {
        SceneCamera {
            center: self.camera.center,
            zoom: self.camera.zoom,
            viewport: self.camera.viewport,
            focus_elevation_meters: self.camera.focus_elevation_meters,
        }
    }

    pub fn for_id(&self, id: EntityId) -> impl Iterator<Item = (SceneUnit, &[PresentedSprite])> {
        let frame = &self.client.rendered_frame;
        let painted = frame.painted_units();
        let start = painted.partition_point(|u| u.id < id);
        let missing = painted.get(start).is_none_or(|u| u.id != id);
        // Offscreen entities are absent even on a fully current frame.
        let (units, offset) = if missing && !self.client.capture.current_view {
            let pending = self
                .pending
                .get_or_init(|| map::scene::gather(self.client, &self.scene, None).0);
            let first = pending.partition_point(|u| u.id < id);
            (&pending[first..], None)
        } else {
            (&painted[start..], Some(start))
        };
        let layers = units
            .iter()
            .take_while(move |u| u.id == id)
            .enumerate()
            .map(move |(i, &unit)| (unit, offset.map_or(&[][..], |start| frame.parts(start + i))));
        let presented = layers.clone().any(|(_, parts)| !parts.is_empty());
        layers.filter(move |(_, parts)| !presented || !parts.is_empty())
    }
}

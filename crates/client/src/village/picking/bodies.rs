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
    candidates: OnceCell<Vec<EntityId>>,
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
            candidates: OnceCell::new(),
        }
    }

    /// Pointer feedback belongs to what is currently on the screen. A
    /// command or selection still checks new arrivals between draws too.
    pub fn displayed(client: &'a Client) -> Self {
        let bodies = Self::new(client);
        if client.rendered_frame.has_frame() {
            let _ = bodies.pending.set(Vec::new());
        }
        bodies
    }

    pub fn projection(&self) -> SceneCamera {
        SceneCamera {
            center: self.camera.center,
            zoom: self.camera.zoom,
            viewport: self.camera.viewport,
            focus_elevation_meters: self.camera.focus_elevation_meters,
        }
    }

    /// Exactly the IDs that can pass for_id, including those introduced
    /// since the last successful draw. The two sets overlap heavily.
    pub fn candidates(&self) -> &[EntityId] {
        self.candidates.get_or_init(|| {
            let frame = self.client.rendered_frame.painted_units();
            let pending = self
                .pending
                .get_or_init(|| map::scene::gather(self.client, &self.scene, None).0);
            let mut ids: Vec<_> = frame.iter().chain(pending).map(|u| u.id).collect();
            ids.sort_unstable();
            ids.dedup();
            ids
        })
    }

    pub fn for_id(&self, id: EntityId) -> impl Iterator<Item = (SceneUnit, &[PresentedSprite])> {
        let frame = &self.client.rendered_frame;
        let painted = frame.painted_units();
        let start = painted.partition_point(|u| u.id < id);
        let missing = painted.get(start).is_none_or(|u| u.id != id);
        // A tick can introduce this ID between successful draws.
        let (units, offset) = if missing {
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

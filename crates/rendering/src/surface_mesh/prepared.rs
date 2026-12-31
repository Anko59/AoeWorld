//! View-local terrain demand and appearance, independent of actor animation.
use super::*;

/// Native geometry is immutable after loading. A new camera, terrain or
/// foundation snapshot needs a new plan; animation residency does not.
pub struct PreparedTerrain {
    surfaces: Vec<ProjectedSurfaceTriangle>,
    required: Vec<u32>,
    streamed_cliffs: bool,
    pub(crate) packets: std::cell::RefCell<crate::game_renderer::GroundPackets>,
}

impl PreparedTerrain {
    pub fn new<'a>(
        art: &mut GameArt,
        terrain: impl Into<SceneGround<'a>>,
        surfaces: &[ProjectedSurfaceTriangle],
        camera: SceneCamera,
    ) -> Self {
        // Density selection must precede material assignment. Keep the chosen
        // level and demand for the lifetime of this camera/ground snapshot.
        // Only refined unit meshes carry the unresolved coast stencil.
        // Use the actual packets since zoom alone does not determine the LOD.
        let coast = surfaces
            .iter()
            .any(|face| face.texture_blend.is_some_and(|pair| pair[0].uv[3] < 0.0));
        let mut required = streaming::frames(art, terrain.into(), camera, coast);
        required.extend(scene_cliff_native_frames(art, surfaces));
        Self {
            required,
            ..Self::textured(art, surfaces)
        }
    }

    pub(crate) fn textured(art: &GameArt, surfaces: &[ProjectedSurfaceTriangle]) -> Self {
        let streamed_cliffs = art.environment.get(264).is_some();
        let mut surfaces = surfaces.to_vec();
        // Share the material lookup across each run. Cliff packets contain
        // physical LRU addresses and must still resolve at submission.
        for run in surfaces.split_mut(|face| streamed_cliffs && face.needs_cliff_art()) {
            if !run.is_empty() {
                apply_terrain_textures(run, art);
            }
        }
        Self {
            surfaces,
            required: Vec::new(),
            streamed_cliffs,
            packets: Default::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn resolved(surfaces: Vec<ProjectedSurfaceTriangle>) -> Self {
        Self {
            surfaces,
            required: Vec::new(),
            streamed_cliffs: false,
            packets: Default::default(),
        }
    }

    pub fn required(&self) -> &[u32] {
        &self.required
    }

    pub fn resident_bytes(&self) -> usize {
        self.surfaces.capacity() * size_of::<ProjectedSurfaceTriangle>()
            + self.required.capacity() * size_of::<u32>()
            + self.packets.borrow().resident_bytes()
    }

    pub(crate) fn geometry(&self) -> &[ProjectedSurfaceTriangle] {
        &self.surfaces
    }

    pub(crate) fn has_streamed(&self) -> bool {
        self.streamed_cliffs
    }

    pub(crate) fn streamed(&self, face: &ProjectedSurfaceTriangle) -> bool {
        self.streamed_cliffs && face.needs_cliff_art()
    }

    pub(crate) fn resolve(
        &self,
        art: &GameArt,
        mut face: ProjectedSurfaceTriangle,
    ) -> ProjectedSurfaceTriangle {
        if self.streamed(&face) {
            apply_terrain_textures(std::slice::from_mut(&mut face), art);
        }
        face
    }

    pub(crate) fn surfaces<'a>(
        &'a self,
        art: &'a GameArt,
    ) -> impl Iterator<Item = ProjectedSurfaceTriangle> + 'a {
        self.surfaces
            .iter()
            .copied()
            .map(|face| self.resolve(art, face))
    }
}

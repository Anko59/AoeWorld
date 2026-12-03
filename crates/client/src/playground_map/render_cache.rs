use super::{Client, scene::PreparedScene};
use aoe_rendering::{SceneCamera, SceneResource, SceneUnit};
use std::rc::Rc;

/// Pixels that can represent each requested native layer during this turn.
pub(crate) struct NativeCoverage<'a> {
    covered: Vec<u32>,
    substitutes: &'a [(u32, u32)],
    pub(crate) keep: Vec<u32>,
}
fn resident(art: &aoe_rendering::GameArt, id: u32) -> bool {
    id.checked_sub(1)
        .and_then(|i| art.resident.get(i as usize))
        .is_some_and(Option::is_some)
}
impl<'a> NativeCoverage<'a> {
    pub(crate) fn new(art: &aoe_rendering::GameArt, substitutes: &'a [(u32, u32)]) -> Self {
        let mut covered = Vec::new();
        let mut cold = Vec::new();
        let mut keep = Vec::new();
        for &(requested, fallback) in substitutes {
            if resident(art, fallback) {
                covered.push(requested);
                keep.push(fallback);
            } else {
                cold.push(requested);
            }
        }
        for ids in [&mut covered, &mut cold, &mut keep] {
            ids.sort_unstable();
            ids.dedup();
        }
        covered.retain(|id| cold.binary_search(id).is_err());
        Self {
            covered,
            substitutes,
            keep,
        }
    }
    pub(crate) fn prioritize(&self, required: &mut [u32]) {
        // Stable two-way partition: no general comparison sort is needed for
        // the binary cold/covered priority, and each group retains its order.
        let mut warm = Vec::new();
        let mut cold = 0;
        for index in 0..required.len() {
            let id = required[index];
            if self.covered.binary_search(&id).is_ok() {
                warm.push(id);
            } else {
                required[cold] = id;
                cold += 1;
            }
        }
        required[cold..].copy_from_slice(&warm);
    }
    pub(crate) fn ready(&self, art: &aoe_rendering::GameArt, required: &[u32]) -> bool {
        required
            .iter()
            .all(|&id| resident(art, id) || self.covered.binary_search(&id).is_ok())
            && self
                .substitutes
                .iter()
                .all(|&(id, fallback)| resident(art, id) || resident(art, fallback))
    }
}

struct RenderedFrame<S> {
    scene: Rc<S>,
    units: Vec<SceneUnit>,
    resources: Vec<(SceneResource, Option<usize>)>,
    camera: SceneCamera,
    grid: bool,
    animation: usize,
    moving_animation: Option<usize>,
}

struct SelectionRepaint<S> {
    scene: Rc<S>,
    units: Vec<SceneUnit>,
    resources: Vec<SceneResource>,
    camera: SceneCamera,
    grid: bool,
    animation: usize,
}

/// Remembers only the last successfully rendered, currently visible frame.
pub(crate) struct RenderFrameCache<S> {
    previous: Option<RenderedFrame<S>>,
    invalidated: bool,
}

impl<S> Default for RenderFrameCache<S> {
    fn default() -> Self {
        Self {
            previous: None,
            invalidated: false,
        }
    }
}

impl<S> RenderFrameCache<S> {
    pub(crate) fn painted_units(&self) -> &[SceneUnit] {
        self.previous.as_ref().map_or(&[], |frame| &frame.units)
    }

    pub(super) fn last_scene(&self) -> Option<Rc<S>> {
        self.previous.as_ref().map(|frame| frame.scene.clone())
    }

    pub(crate) fn prefetch_ready(&self) -> bool {
        self.previous
            .as_ref()
            .is_some_and(|frame| !frame.units.is_empty())
    }

    pub(crate) fn resident_bytes(&self, scene_bytes: impl FnOnce(&S) -> usize) -> usize {
        self.previous.as_ref().map_or(0, |frame| {
            scene_bytes(&frame.scene)
                + frame.units.capacity() * std::mem::size_of::<SceneUnit>()
                + frame.resources.capacity() * std::mem::size_of::<(SceneResource, Option<usize>)>()
        })
    }

    pub(crate) fn position(&self, id: aoe_core::EntityId) -> Option<[f64; 2]> {
        self.unit(id).map(|unit| unit.position)
    }

    pub(crate) fn unit(&self, id: aoe_core::EntityId) -> Option<SceneUnit> {
        // Scene units preserve the authoritative BTreeMap's entity-ID order.
        let units = &self.previous.as_ref()?.units;
        let index = units.binary_search_by_key(&id, |unit| unit.id).ok()?;
        Some(units[index])
    }

    pub(crate) fn building_parts(&self, id: aoe_core::EntityId) -> &[SceneUnit] {
        let Some(frame) = &self.previous else {
            return &[];
        };
        let start = frame.units.partition_point(|unit| unit.id < id);
        let matching = &frame.units[start..];
        &matching[..matching.partition_point(|unit| unit.id == id)]
    }

    fn cleared_selection(&self) -> Option<SelectionRepaint<S>> {
        let frame = self.previous.as_ref()?;
        if !frame.units.iter().any(|unit| unit.visual.selected()) {
            return None;
        }
        let mut units = frame.units.clone();
        for unit in &mut units {
            unit.visual = unit.visual.with_selected(false);
        }
        Some(SelectionRepaint {
            scene: frame.scene.clone(),
            units,
            resources: frame
                .resources
                .iter()
                .map(|(resource, _)| *resource)
                .collect(),
            camera: frame.camera,
            grid: frame.grid,
            animation: frame.animation,
        })
    }

    fn matching_scene(&self, scene: &Rc<S>) -> Option<&RenderedFrame<S>> {
        self.previous
            .as_ref()
            .filter(|frame| Rc::ptr_eq(&frame.scene, scene))
    }

    /// Borrow displayed geometry only while terrain and camera still match.
    /// Art invalidation keeps these pixels until a replacement succeeds.
    pub(crate) fn picking_units(&self, scene: &Rc<S>) -> Option<&[SceneUnit]> {
        self.matching_scene(scene)
            .map(|frame| frame.units.as_slice())
    }

    pub(crate) fn picking_resources(
        &self,
        scene: &Rc<S>,
    ) -> Option<impl Iterator<Item = SceneResource>> {
        self.matching_scene(scene)
            .map(|frame| frame.resources.iter().map(|(resource, _)| *resource))
    }

    pub(crate) fn clear(&mut self) {
        self.previous = None;
        self.invalidated = false;
    }

    pub(crate) fn invalidate(&mut self) {
        self.invalidated = true;
    }

    fn needs_render(
        &self,
        scene: &Rc<S>,
        art: &aoe_rendering::GameArt,
        units: &[SceneUnit],
        resources: &[SceneResource],
        grid: bool,
        animation: usize,
        camera: SceneCamera,
    ) -> bool {
        if self.invalidated {
            return true;
        }
        let Some(previous) = &self.previous else {
            return true;
        };
        !Rc::ptr_eq(&previous.scene, scene)
            || previous.units.iter().copied().ne(units
                .iter()
                .map(|unit| aoe_rendering::scene_unit_render_key(art, *unit, camera)))
            || previous
                .resources
                .iter()
                .copied()
                .ne(resources.iter().map(|r| {
                    (
                        *r,
                        aoe_rendering::scene_resource_animation_frame(art, *r, animation, camera),
                    )
                }))
            || previous.grid != grid
            || previous.moving_animation != moving_animation(art, units, animation, camera)
    }

    fn record_success(
        &mut self,
        scene: &Rc<S>,
        art: &aoe_rendering::GameArt,
        units: &[SceneUnit],
        resources: &[SceneResource],
        grid: bool,
        animation: usize,
        camera: SceneCamera,
    ) {
        self.invalidated = false;
        self.previous = Some(RenderedFrame {
            scene: scene.clone(),
            units: units
                .iter()
                .map(|unit| aoe_rendering::scene_unit_render_key(art, *unit, camera))
                .collect(),
            resources: resources
                .iter()
                .map(|r| {
                    (
                        *r,
                        aoe_rendering::scene_resource_animation_frame(art, *r, animation, camera),
                    )
                })
                .collect(),
            camera,
            grid,
            animation,
            moving_animation: moving_animation(art, units, animation, camera),
        });
    }
}

fn moving_animation(
    art: &aoe_rendering::GameArt,
    units: &[SceneUnit],
    animation: usize,
    camera: SceneCamera,
) -> Option<usize> {
    units
        .iter()
        .any(|unit| aoe_rendering::scene_unit_animates(art, *unit, camera))
        .then_some(animation)
}

pub(in super::super) fn render_if_changed(
    client: &mut Client,
    scene: &Rc<PreparedScene>,
    units: &[SceneUnit],
    resources: &[SceneResource],
    camera: SceneCamera,
    animation: usize,
    grid: bool,
) -> Result<bool, String> {
    if !client.rendered_frame.needs_render(
        scene,
        &client.art,
        units,
        resources,
        grid,
        animation,
        camera,
    ) {
        client.capture.current_view = true;
        return Ok(false);
    }

    let result = {
        let terrain_plan = scene.terrain_plan(&mut client.art);
        let Client {
            renderer, art, fog, ..
        } = client;
        renderer.render_prepared_world_with_fog(
            art,
            &scene.terrain,
            &terrain_plan,
            resources,
            units,
            camera,
            animation,
            grid,
            !fog.disabled(),
            &|point| fog.brightness(point),
        )
    };
    if !result? {
        return Ok(false);
    }
    client.rendered_frame.record_success(
        scene,
        &client.art,
        units,
        resources,
        grid,
        animation,
        camera,
    );
    client.capture.current_view = true;
    client.capture.frame = client.capture.frame.saturating_add(1);
    Ok(true)
}

/// Selection can change while new native sprite frames are still streaming.
/// Reuse the last painted poses and camera so deselection can appear now.
pub(in super::super) fn repaint_cleared_selection(client: &mut Client) -> Result<bool, String> {
    let Some(frame) = client.rendered_frame.cleared_selection() else {
        return Ok(false);
    };
    let result = render_if_changed(
        client,
        &frame.scene,
        &frame.units,
        &frame.resources,
        frame.camera,
        frame.animation,
        frame.grid,
    );
    // These pixels can still represent an older camera view or game tick.
    client.capture.current_view = false;
    result.map(|_| false)
}

#[path = "render_cache/tests.rs"]
#[cfg(test)]
mod tests;

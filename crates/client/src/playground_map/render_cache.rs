use super::{Client, scene::PreparedScene};
use aoe_rendering::{SceneCamera, SceneResource, SceneUnit};
use std::rc::Rc;

/// Pixels that can represent each requested native layer during this turn.
pub(crate) struct NativeCoverage<'a> {
    covered: Vec<u32>,
    substitutes: &'a [(u32, u32, bool)],
    pub(crate) keep: Vec<u32>,
}
fn resident(art: &aoe_rendering::GameArt, id: u32) -> bool {
    id.checked_sub(1)
        .and_then(|i| art.resident.get(i as usize))
        .is_some_and(Option::is_some)
}
impl<'a> NativeCoverage<'a> {
    pub(crate) fn new(art: &aoe_rendering::GameArt, substitutes: &'a [(u32, u32, bool)]) -> Self {
        let mut covered = Vec::new();
        let mut cold = Vec::new();
        let mut keep = Vec::new();
        for &(requested, fallback, blocks) in substitutes {
            if resident(art, fallback) {
                keep.push(fallback);
                if blocks {
                    covered.push(requested);
                }
            } else if blocks {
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
    pub(crate) fn prioritize(&self, required: &mut [u32]) -> usize {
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
        cold
    }
    pub(crate) fn ready(&self, art: &aoe_rendering::GameArt, required: &[u32]) -> bool {
        required
            .iter()
            .all(|&id| resident(art, id) || self.covered.binary_search(&id).is_ok())
            && self.substitutes.iter().all(|&(id, fallback, blocks)| {
                !blocks || resident(art, id) || resident(art, fallback)
            })
    }
}

fn leading(view: aoe_core::Camera, ahead: [f64; 2]) -> bool {
    ahead != view.center
        && crate::strategic::lod_for_viewport(view.zoom * 0.5, view.viewport)
            != crate::strategic::Lod::Sprites
}

/// The tail has usable pixels for every semantic user, protected by
/// NativeCoverage::keep. Prefer the first pose beyond the leading edge
/// to a better pose already covered. Neither can delay presentation.
fn prioritize_lead(
    required: &mut Vec<u32>,
    cold: usize,
    prefetch: &mut Vec<u32>,
    choices: &[(u32, u32, bool)],
) {
    let mut seen = std::collections::BTreeSet::new();
    let mut edge = Vec::new();
    for &(id, fallback, blocks) in choices {
        if blocks && fallback == 0 && seen.insert(id) {
            edge.push(id);
            if edge.len() == 64 {
                break;
            }
        }
    }
    if !edge.is_empty() {
        edge.extend(required.drain(cold..));
        edge.append(prefetch);
        *prefetch = edge;
    }
}

#[derive(Default)]
struct Survey {
    camera: Option<aoe_core::Camera>,
    since: usize,
}
impl Survey {
    fn sample(&mut self, camera: aoe_core::Camera, now: usize) -> bool {
        if self.camera != Some(camera) {
            self.camera = Some(camera);
            self.since = now;
        }
        // Keep requesting the band across successive updates, including
        // the turn that accepts each response. A gap drops unused replies.
        (300..=1850).contains(&now.saturating_sub(self.since))
    }
}

pub(in super::super) fn lead_center(client: &mut Client) -> Option<[f64; 2]> {
    if client.native.is_none() || !client.rendered_frame.prefetch_ready() {
        return None;
    }
    if leading(client.camera, client.terrain_ahead) {
        client.rendered_frame.survey = Survey::default();
        return Some(client.terrain_ahead);
    }
    if client.rendered_frame.previous.as_ref().is_none_or(|frame| {
        frame.camera.center != client.camera.center
            || frame.camera.zoom != client.camera.zoom
            || frame.camera.viewport != client.camera.viewport
    }) {
        client.rendered_frame.survey = Survey::default();
        return None;
    }
    if crate::strategic::lod_for_viewport(client.camera.zoom * 0.5, client.camera.viewport)
        != crate::strategic::Lod::Sprites
        && client
            .rendered_frame
            .survey
            .sample(client.camera, client.last_frame as usize)
    {
        return Some(client.camera.center);
    }
    None
}

pub(in super::super) fn lead(
    client: &Client,
    ahead: &[SceneUnit],
    mut camera: SceneCamera,
    required: &mut Vec<u32>,
    cold: usize,
    prefetch: &mut Vec<u32>,
) {
    if ahead.is_empty() {
        return;
    }
    if camera.center == client.terrain_ahead {
        camera.viewport = camera.viewport.map(|v| v * 2.0);
    }
    camera.center = client.terrain_ahead;
    let choices = aoe_rendering::scene_native_substitutes(
        &client.art,
        ahead,
        &[],
        camera,
        client.last_frame as usize,
    );
    prioritize_lead(required, cold, prefetch, &choices);
}

struct RenderedFrame<S> {
    picks: aoe_rendering::PresentedPicks,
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
    survey: Survey,
    invalidated: bool,
}

impl<S> Default for RenderFrameCache<S> {
    fn default() -> Self {
        Self {
            previous: None,
            survey: Survey::default(),
            invalidated: false,
        }
    }
}

impl<S> RenderFrameCache<S> {
    pub(crate) fn has_frame(&self) -> bool {
        self.previous.is_some()
    }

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
            frame.picks.resident_bytes()
                + scene_bytes(&frame.scene)
                + frame.units.capacity() * std::mem::size_of::<SceneUnit>()
                + frame.resources.capacity() * std::mem::size_of::<(SceneResource, Option<usize>)>()
        })
    }

    pub(crate) fn parts(&self, index: usize) -> &[aoe_rendering::PresentedSprite] {
        self.previous
            .as_ref()
            .map_or(&[], |frame| frame.picks.parts(index))
    }

    pub(crate) fn mask_bytes(&self, masks: &aoe_rendering::PickMasks) -> usize {
        masks.bytes()
            + self
                .previous
                .as_ref()
                .map_or(0, |f| f.picks.retired_bytes(masks))
    }

    pub(crate) fn view(&self) -> Option<(aoe_core::Camera, &Rc<S>)> {
        let frame = self.previous.as_ref()?;
        let c = frame.camera;
        Some((
            aoe_core::Camera {
                center: c.center,
                zoom: c.zoom,
                viewport: c.viewport,
                focus_elevation_meters: c.focus_elevation_meters,
            },
            &frame.scene,
        ))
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
    #[cfg(test)]
    pub(crate) fn picking_units(&self, scene: &Rc<S>) -> Option<&[SceneUnit]> {
        self.matching_scene(scene)
            .map(|frame| frame.units.as_slice())
    }

    pub(crate) fn picking_animation(&self, scene: &Rc<S>) -> Option<usize> {
        self.matching_scene(scene).map(|frame| frame.animation)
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
        self.survey = Survey::default();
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
    ) -> &mut RenderedFrame<S> {
        self.invalidated = false;
        self.previous.insert(RenderedFrame {
            picks: Default::default(),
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
        })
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

    let mut picks = aoe_rendering::PresentedPicks::default();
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
            &mut picks,
        )
    };
    if !result? {
        return Ok(false);
    }
    client
        .rendered_frame
        .record_success(
            scene,
            &client.art,
            units,
            resources,
            grid,
            animation,
            camera,
        )
        .picks = picks;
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

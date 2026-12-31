//! One projected terrain snapshot shared by rendering, contacts and picking.
use super::*;
use aoe_rendering::{ProjectedSurfaceTriangle, SceneCamera};
#[path = "scene/actors.rs"]
mod actors;
#[path = "scene/civilisations.rs"]
mod civilisations;
pub(crate) use civilisations::{building_picture, far_building_key, preview_building};
#[path = "scene/units.rs"]
mod unit_scene;
pub(in super::super) use unit_scene::gather;
#[cfg(test)]
pub(in super::super) use unit_scene::units;
#[path = "scene/bridges.rs"]
mod bridges;
#[path = "scene/contacts.rs"]
mod contacts;
use contacts::Contacts;
#[path = "scene/foundations.rs"]
mod foundations;
#[path = "scene/patches.rs"]
mod patches;
pub(crate) use patches::GroundMesh;
pub(in super::super) use patches::PatchCache;
#[path = "scene/projectiles.rs"]
mod projectiles;
#[path = "scene/roads.rs"]
mod roads;
use foundations::{FoundationKey, foundation_key};

#[cfg(test)]
#[path = "scene/tests/cache.rs"]
mod cache_tests;
#[cfg(test)]
#[path = "scene/tests/ordering.rs"]
mod ordering_tests;
#[cfg(test)]
#[path = "scene/tests/petard.rs"]
mod petard_tests;
#[cfg(test)]
#[path = "scene/tests/relics/mod.rs"]
mod relics_tests;
#[cfg(test)]
#[path = "scene/tests/review.rs"]
pub(super) mod review_tests;
#[cfg(test)]
#[path = "scene/tests/worker.rs"]
mod worker_tests;

pub(crate) struct PreparedScene {
    ground_range: [f64; 2],
    camera: Camera,
    actor_extents: Option<[[f64; 2]; 2]>,
    foundations: Vec<FoundationKey>,
    foundation_view: Option<[[f64; 2]; 2]>,
    /// Samples of a scene built in one piece. Streamed ground shares `ground`.
    pub terrain: Vec<SceneTerrain>,
    ground: Vec<Rc<aoe_rendering::GroundPatch>>,
    pub decorations: Vec<SceneDecoration>,
    pub triangles: Vec<ProjectedSurfaceTriangle>,
    pub(super) resource_heights: RefCell<resources::ResourceHeights>,
    terrain_plan: RefCell<Option<aoe_rendering::PreparedTerrain>>,
    contacts: Contacts,
    /// Streamed ground: the chunk meshes in view, in key order. They hold their
    /// own contacts, so a camera move builds none.
    meshes: Vec<((i32, i32), Rc<GroundMesh>)>,
}

fn streamed_patches(client: &Client) -> bool {
    client.map_content_hash.is_some() && !client.surface_fixture
}

pub(in super::super) fn advance_terrain(client: &mut Client) {
    if !streamed_patches(client) || super::super::strategic::active(client) {
        return;
    }
    let mut patches = std::mem::take(&mut client.terrain_patches);
    if patches.advance(client, heights::ahead_camera(client)) {
        client.terrain_scene.get_mut().take();
    }
    client.terrain_patches = patches;
}

pub(in super::super) fn prepare_frame(client: &Client) -> Option<Rc<PreparedScene>> {
    if !streamed_patches(client) {
        return Some(prepare(client));
    }
    if let Some(scene) = client.terrain_scene.borrow().as_ref()
        && scene.camera == client.camera
    {
        return Some(scene.clone());
    }
    let mut scene = client.terrain_patches.scene(client)?;
    finish_scene(client, &mut scene);
    let scene = Rc::new(scene);
    *client.terrain_scene.borrow_mut() = Some(scene.clone());
    Some(scene)
}

pub(in super::super) fn prepare(client: &Client) -> Rc<PreparedScene> {
    if streamed_patches(client) && !super::super::strategic::active(client) {
        return client
            .rendered_frame
            .last_scene()
            .or_else(|| client.terrain_scene.borrow().clone())
            .unwrap_or_else(|| Rc::new(PreparedScene::new(client.camera, Vec::new())));
    }
    if let Some(scene) = client.terrain_scene.borrow().as_ref()
        && scene.camera == client.camera
    {
        return scene.clone();
    }
    if super::super::strategic::active(client) {
        let scene = Rc::new(PreparedScene::new(client.camera, Vec::new()));
        *client.terrain_scene.borrow_mut() = Some(scene.clone());
        return scene;
    }
    #[cfg(feature = "frame-bench")]
    let samples = super::super::perf::Scope::new(30);
    let mut terrain = scene_terrain(client);
    #[cfg(feature = "frame-bench")]
    drop(samples);
    #[cfg(feature = "frame-bench")]
    let foundations_stage = super::super::perf::Scope::new(31);
    let foundation_view = foundations::view_bounds(&terrain, &client.art);
    let foundations = client
        .village
        .buildings
        .iter()
        .map(foundation_key)
        .filter(|key| foundations::in_view(key, foundation_view))
        .collect::<Vec<_>>();
    paint_foundations(client, &mut terrain, foundation_view);
    #[cfg(feature = "frame-bench")]
    drop(foundations_stage);
    #[cfg(feature = "frame-bench")]
    let mesh = super::super::perf::Scope::new(32);
    let mut scene = PreparedScene::new(client.camera, terrain);
    #[cfg(feature = "frame-bench")]
    drop(mesh);
    scene.foundations = foundations;
    scene.foundation_view = foundation_view;
    finish_scene(client, &mut scene);
    let scene = Rc::new(scene);
    *client.terrain_scene.borrow_mut() = Some(scene.clone());
    scene
}

fn finish_scene(client: &Client, scene: &mut PreparedScene) {
    // Streaming changes atlas addresses. Culling uses the dimensions that
    // were established when the art was installed.
    scene.actor_extents = Some(
        client
            .scene_actor_extents
            .as_ref()
            .map(|bounds| bounds.0)
            .unwrap_or_else(|| client.art.scene_actor_extents()),
    );
    #[cfg(feature = "frame-bench")]
    let _dressing = super::super::perf::Scope::new(33);
    scene.decorations = decorations::for_scene(client, scene);
}

fn paint_foundations(client: &Client, terrain: &mut [SceneTerrain], view: Option<[[f64; 2]; 2]>) {
    let buildings = client
        .village
        .buildings
        .iter()
        .filter(|building| foundations::footprint_in_view(building.footprint, view));
    let units = buildings
        .clone()
        .filter(|building| {
            matches!(
                building.kind,
                aoe_protocol::BuildingKind::Farm | aoe_protocol::BuildingKind::Dock
            )
        })
        .map(|building| aoe_rendering::SceneUnit {
            kind: building_kind(building),
            id: building.id,
            position: super::super::village::building_center(building),
            visual: aoe_rendering::SceneUnitVisual::new(false)
                .with_building_size(building_size(building)),
            facing: crate::building_ui::building_facing(
                building.kind,
                building.progress_permille,
                building.footprint,
                |_| false,
            ),
            elevation_meters: 0.0,
        })
        .collect::<Vec<_>>();
    aoe_rendering::apply_building_foundations(terrain, &client.art, &units);
    roads::paint(terrain, buildings);
}

fn building_size(building: &aoe_protocol::GameplayBuildingState) -> [u8; 2] {
    [building.footprint.width(), building.footprint.height()]
        .map(|size| u8::try_from(size).unwrap_or_default())
}

pub(in super::super) fn replace_buildings(
    client: &mut Client,
    buildings: Vec<aoe_protocol::GameplayBuildingState>,
) {
    let before = std::mem::take(&mut client.village.buildings);
    buildings_changed(client, &before, &buildings);
    client.village.buildings = buildings;
}

/// Building updates are the only foundation mutations. Compare the buildings
/// that changed here once per update, not for each ground projection. Both
/// lists are ordered by ID; a building in neither has not changed.
pub(in super::super) fn buildings_changed(
    client: &mut Client,
    before: &[aoe_protocol::GameplayBuildingState],
    after: &[aoe_protocol::GameplayBuildingState],
) {
    client.presentation.invalidate_sites(before, after);
    super::super::strategic::note_sites(&client.village, before, after);
    let row = |b: &aoe_protocol::GameplayBuildingState| (b.id, b.player);
    if !before.iter().map(row).eq(after.iter().map(row)) {
        *client.village.own_rows.get_mut() = None;
    }
    if streamed_patches(client) {
        foundations::invalidate_changed_patches(&mut client.terrain_patches, before, after);
        return;
    }
    let changed = client
        .terrain_scene
        .get_mut()
        .as_ref()
        .is_some_and(|scene| {
            let shown = |buildings: &[aoe_protocol::GameplayBuildingState]| -> Vec<_> {
                buildings
                    .iter()
                    .map(|b| (b.id, foundation_key(b)))
                    .filter(|(_, key)| foundations::in_view(key, scene.foundation_view))
                    .collect()
            };
            shown(before) != shown(after)
        });
    if changed {
        client.terrain_scene.get_mut().take();
    }
}

impl PreparedScene {
    pub(in super::super) fn terrain_plan(
        &self,
        art: &mut aoe_rendering::GameArt,
    ) -> std::cell::Ref<'_, aoe_rendering::PreparedTerrain> {
        if self.terrain_plan.borrow().is_none() {
            let plan = aoe_rendering::PreparedTerrain::new(
                art,
                self.ground(),
                &self.triangles,
                SceneCamera {
                    center: self.camera.center,
                    zoom: self.camera.zoom,
                    viewport: self.camera.viewport,
                    focus_elevation_meters: self.camera.focus_elevation_meters,
                },
            );
            *self.terrain_plan.borrow_mut() = Some(plan);
        }
        std::cell::Ref::map(self.terrain_plan.borrow(), |plan| {
            plan.as_ref().expect("prepared terrain plan")
        })
    }

    pub(super) fn ground(&self) -> aoe_rendering::SceneGround<'_> {
        if self.ground.is_empty() {
            aoe_rendering::SceneGround::Tiles(&self.terrain)
        } else {
            aoe_rendering::SceneGround::Patches(&self.ground)
        }
    }

    pub(crate) fn resident_bytes(&self) -> usize {
        std::mem::size_of_val(&self.actor_extents)
            + std::mem::size_of_val(&self.foundation_view)
            + self.contacts.resident_bytes()
            + self.ground.capacity() * size_of::<Rc<aoe_rendering::GroundPatch>>()
            + self.meshes.capacity() * size_of::<((i32, i32), Rc<GroundMesh>)>()
            + self.resource_heights.borrow().resident_bytes()
            + self.terrain.capacity() * size_of::<SceneTerrain>()
            + self.decorations.capacity() * size_of::<SceneDecoration>()
            + self.triangles.capacity() * size_of::<ProjectedSurfaceTriangle>()
            + self
                .terrain_plan
                .borrow()
                .as_ref()
                .map_or(0, |p| p.resident_bytes())
            + self.foundations.capacity() * size_of::<FoundationKey>()
    }

    pub(super) fn new(camera: Camera, terrain: Vec<SceneTerrain>) -> Self {
        let triangles = aoe_rendering::projected_surface_triangles(
            &terrain,
            SceneCamera {
                center: camera.center,
                zoom: camera.zoom,
                viewport: camera.viewport,
                focus_elevation_meters: camera.focus_elevation_meters,
            },
        );
        let contacts = Contacts::new(&triangles);
        Self::from_triangles(camera, terrain, triangles, contacts)
    }

    fn from_triangles(
        camera: Camera,
        terrain: Vec<SceneTerrain>,
        triangles: Vec<ProjectedSurfaceTriangle>,
        contacts: Contacts,
    ) -> Self {
        #[cfg(feature = "frame-bench")]
        {
            use aoe_rendering::frame_cost::{Counter, add};
            add(Counter::SceneBuilds, 1);
            add(Counter::ProjectedTiles, terrain.len());
        }
        Self {
            camera,
            ground_range: contacts.range,
            actor_extents: None,
            foundations: Vec::new(),
            foundation_view: None,
            terrain,
            ground: Vec::new(),
            decorations: Vec::new(),
            triangles,
            resource_heights: RefCell::default(),
            terrain_plan: RefCell::new(None),
            contacts,
            meshes: Vec::new(),
        }
    }

    /// The height the ground is drawn at, or `None` off the displayed ground.
    pub(crate) fn height(&self, world: [f64; 2]) -> Option<f64> {
        if self.meshes.is_empty() {
            return self.contacts.height(&self.triangles, world);
        }
        let [x, y] = world.map(|v| (v.floor() as i32).div_euclid(CHUNK_TILES));
        let own = self.mesh((x, y)).and_then(|mesh| mesh.height(world));
        // A bank or cliff rim can reach over the edge of its own chunk.
        own.or_else(|| {
            (y - 1..=y + 1)
                .flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)))
                .filter(|&key| key != (x, y))
                .find_map(|key| self.mesh(key)?.height(world))
        })
    }

    pub(super) fn mesh(&self, key: (i32, i32)) -> Option<&Rc<GroundMesh>> {
        let index = self.meshes.binary_search_by_key(&key, |(k, _)| *k).ok()?;
        Some(&self.meshes[index].1)
    }
}

#[cfg(test)]
#[path = "scene/tests/contacts.rs"]
mod tests;

#[path = "scene/appearance.rs"]
mod appearance;
pub(crate) use appearance::building_kind;
pub(in super::super) use appearance::rubble_ticks;
use appearance::{standing_building_kind, target_distance};

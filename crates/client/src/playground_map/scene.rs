//! One projected terrain snapshot shared by rendering, contacts and picking.
use super::*;
use aoe_rendering::{ProjectedSurfaceTriangle, SceneCamera};
#[path = "scene/actors.rs"]
mod actors;
#[path = "scene/civilisations.rs"]
mod civilisations;
pub(crate) use civilisations::{far_building_key, preview_building};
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
            .unwrap_or_else(|| client.art.scene_actor_extents()),
    );
    #[cfg(feature = "frame-bench")]
    let _dressing = super::super::perf::Scope::new(33);
    if scene.meshes.is_empty() {
        scene.decorations = decorations::for_scene(client, scene);
    } else {
        let visible = resident_visible_tiles(client);
        let shown = |d: &&SceneDecoration| {
            let [x, y] = d.position.map(|v| v.floor() as i32);
            visible.contains(aoe_core::TileCoord::new(x, y))
        };
        scene.decorations = scene
            .meshes
            .iter()
            .flat_map(|(_, mesh)| mesh.decorations.iter().filter(shown).copied())
            .collect();
    }
}

fn paint_foundations(client: &Client, terrain: &mut [SceneTerrain], view: Option<[[f64; 2]; 2]>) {
    let buildings = client
        .village
        .buildings
        .iter()
        .filter(|building| foundations::footprint_in_view(building.footprint, view));
    let units = buildings
        .clone()
        .filter(|building| building.kind != aoe_protocol::BuildingKind::Road)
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

/// Building updates are the only foundation mutations. Compare the cached key
/// here once per update, without allocating it again for each ground projection.
pub(in super::super) fn replace_buildings(
    client: &mut Client,
    buildings: Vec<aoe_protocol::GameplayBuildingState>,
) {
    if streamed_patches(client) {
        foundations::invalidate_changed_patches(
            &mut client.terrain_patches,
            &client.village.buildings,
            &buildings,
        );
        client.village.buildings = buildings;
        return;
    }
    let changed = client
        .terrain_scene
        .get_mut()
        .as_ref()
        .is_some_and(|scene| {
            !scene.foundations.iter().copied().eq(buildings
                .iter()
                .map(foundation_key)
                .filter(|key| foundations::in_view(key, scene.foundation_view)))
        });
    if changed {
        client.terrain_scene.get_mut().take();
    }
    client.village.buildings = buildings;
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

/// Subunits from an attacker to its target's centre, or to the edge of a
/// building's footprint; `None` while the client does not know the target.
fn target_distance(client: &Client, unit: &aoe_protocol::GameplayUnitState) -> Option<i64> {
    let target = unit.attack_target?;
    let (x, y) = (i64::from(unit.position.x), i64::from(unit.position.y));
    let (tx, ty) = if let Some(other) = client.units.get(&target) {
        (i64::from(other.position.x), i64::from(other.position.y))
    } else {
        // Snapshots arrive in ID order and merge_buildings preserves it.
        let buildings = &client.village.buildings;
        let index = buildings.binary_search_by_key(&target, |b| b.id).ok()?;
        let footprint = buildings[index].footprint;
        let tile = i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
        (
            x.clamp(
                i64::from(footprint.min.x) * tile,
                i64::from(footprint.max.x) * tile,
            ),
            y.clamp(
                i64::from(footprint.min.y) * tile,
                i64::from(footprint.max.y) * tile,
            ),
        )
    };
    Some(((x - tx).pow(2) + (y - ty).pow(2)).isqrt())
}

pub(crate) fn building_kind(
    building: &aoe_protocol::GameplayBuildingState,
) -> aoe_rendering::SceneUnitKind {
    #[cfg(test)]
    cache_tests::KEY_ENTRIES.with(|count| count.set(count.get() + 1));
    use aoe_rendering::SceneUnitKind as Art;
    let kind = standing_building_kind(building);
    if building.construction == aoe_protocol::ConstructionState::Complete {
        kind
    } else if let Some(art) =
        crate::building_ui::stone_foundation(building.kind, building.progress_permille)
    {
        art
    } else {
        kind.building_id()
            .map_or(kind, |id| Art::foundation(id as i16))
    }
}

fn standing_building_kind(
    building: &aoe_protocol::GameplayBuildingState,
) -> aoe_rendering::SceneUnitKind {
    use aoe_protocol::{Age, BuildingKind as Kind};
    use aoe_rendering::SceneUnitKind as Art;
    if building.kind == Kind::TownCenter && building.age == Age::Dark {
        Art::TownCenter
    } else if building.age == Age::Feudal && building.kind == Kind::LumberCamp {
        Art::FeudalLumberCamp
    } else if building.age == Age::Feudal && building.kind == Kind::MiningCamp {
        Art::FeudalMiningCamp
    } else {
        Art::building(
            crate::building_ui::age_sprite_slot(building.kind, 1000, false, building.age) as u8,
        )
    }
}

/// Full native destruction followed by three seconds of its DAT corpse art.
pub(in super::super) fn rubble_ticks(
    client: &Client,
    building: &aoe_protocol::GameplayBuildingState,
) -> u64 {
    if let Some(millis) = civilisations::rubble_millis(building) {
        return (millis + 3000)
            .saturating_mul(u64::from(client.config.tick_hz))
            .div_ceil(1000);
    }
    let kind = aoe_rendering::SceneUnitKind::building(crate::building_ui::age_sprite_slot(
        building.kind,
        1000,
        false,
        building.age,
    ) as u8);
    let millis = client
        .art
        .compositions
        .iter()
        .find(|b| {
            Some(b.unit_id)
                == kind.oriented_building_id(crate::building_ui::building_facing(
                    building.kind,
                    1000,
                    building.footprint,
                    |_| false,
                ))
        })
        .map_or(0, |b| b.destruction_millis());
    (u64::from(millis) + 3000)
        .saturating_mul(u64::from(client.config.tick_hz))
        .div_ceil(1000)
}

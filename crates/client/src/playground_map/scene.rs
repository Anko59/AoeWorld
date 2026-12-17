//! One projected terrain snapshot shared by rendering, contacts and picking.
use super::*;
use aoe_rendering::{ProjectedSurfaceTriangle, SceneCamera, WorldKeyIndex};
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
#[path = "scene/foundations.rs"]
mod foundations;
#[path = "scene/patches.rs"]
mod patches;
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
    pub terrain: Vec<SceneTerrain>,
    pub decorations: Vec<SceneDecoration>,
    pub triangles: Vec<ProjectedSurfaceTriangle>,
    pub(super) resource_heights: RefCell<resources::ResourceHeights>,
    terrain_plan: RefCell<Option<aoe_rendering::PreparedTerrain>>,
    bucket_keys: WorldKeyIndex,
    buckets: Vec<Vec<usize>>,
    bucket_width: f64,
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
                &self.terrain,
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

    pub(crate) fn resident_bytes(&self) -> usize {
        std::mem::size_of_val(&self.actor_extents)
            + std::mem::size_of_val(&self.foundation_view)
            + self.bucket_keys.resident_bytes()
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
            + self.buckets.capacity() * size_of::<Vec<usize>>()
            + self
                .buckets
                .iter()
                .map(|b| b.capacity() * size_of::<usize>())
                .sum::<usize>()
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
        Self::from_triangles(camera, terrain, triangles)
    }

    fn from_triangles(
        camera: Camera,
        terrain: Vec<SceneTerrain>,
        triangles: Vec<ProjectedSurfaceTriangle>,
    ) -> Self {
        #[cfg(feature = "frame-bench")]
        {
            use aoe_rendering::frame_cost::{Counter, add};
            add(Counter::SceneBuilds, 1);
            add(Counter::ProjectedTiles, terrain.len());
        }
        let bucket_width = triangles
            .iter()
            .filter(|triangle| !triangle.skirt)
            .map(|triangle| {
                let (min, max) = bounds(triangle);
                (max[0] - min[0]).max(max[1] - min[1])
            })
            // A fine mesh only needs nearby tiles for a ground contact.
            // Keep the full face span as a lower bound at coarser zooms.
            .fold(2.0_f64, f64::max);
        let mut bucket_keys = WorldKeyIndex::default();
        let mut buckets = Vec::<Vec<usize>>::new();
        for (index, triangle) in triangles.iter().enumerate().filter(|(_, t)| !t.skirt) {
            let (min, max) = bounds(triangle);
            for y in bucket(min[1], bucket_width)..=bucket(max[1], bucket_width) {
                for x in bucket(min[0], bucket_width)..=bucket(max[0], bucket_width) {
                    let slot = bucket_keys.entry([x, y]);
                    if slot == buckets.len() {
                        buckets.push(Vec::new());
                    }
                    buckets[slot].push(index);
                }
            }
        }
        // World XY corners are integral, and bucket width covers each triangle
        // on both axes: at most four touched buckets per displayed triangle.
        debug_assert!(
            buckets.iter().map(Vec::len).sum::<usize>() <= triangles.len().saturating_mul(4)
        );
        Self {
            camera,
            actor_extents: None,
            foundations: Vec::new(),
            foundation_view: None,
            terrain,
            decorations: Vec::new(),
            triangles,
            resource_heights: RefCell::default(),
            terrain_plan: RefCell::new(None),
            bucket_keys,
            buckets,
            bucket_width,
        }
    }

    /// Query the ground contact surface, including its current LOD. Cosmetic
    /// cliff rims never change eligible ground's source contact coordinates.
    /// Spatial buckets avoid scanning the full mesh for every tree or unit.
    pub(crate) fn height(&self, world: [f64; 2]) -> Option<f64> {
        let key = [
            bucket(world[0], self.bucket_width),
            bucket(world[1], self.bucket_width),
        ];
        let indices = self.buckets.get(self.bucket_keys.get(key)?)?;
        if let Some(height) = indices.iter().find_map(|&index| {
            triangle_height(self.triangles[index].source_ground_points()?, world)
        }) {
            return Some(height);
        }
        indices.iter().find_map(|&index| {
            triangle_height(self.triangles[index].points.map(|p| p.world), world)
        })
    }
}

fn triangle_height(points: [[f64; 3]; 3], world: [f64; 2]) -> Option<f64> {
    let [a, b, c] = points;
    let denominator = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if denominator.abs() < f64::EPSILON {
        return None;
    }
    let first =
        ((b[1] - c[1]) * (world[0] - c[0]) + (c[0] - b[0]) * (world[1] - c[1])) / denominator;
    let second =
        ((c[1] - a[1]) * (world[0] - c[0]) + (a[0] - c[0]) * (world[1] - c[1])) / denominator;
    let third = 1.0 - first - second;
    (first >= -1e-7 && second >= -1e-7 && third >= -1e-7)
        .then_some(first * a[2] + second * b[2] + third * c[2])
}

fn bucket(value: f64, width: f64) -> i32 {
    (value / width).floor() as i32
}
fn bounds(triangle: &ProjectedSurfaceTriangle) -> ([f64; 2], [f64; 2]) {
    triangle
        .points
        .iter()
        .map(|p| p.world)
        .chain(triangle.source_ground_points().into_iter().flatten())
        .fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(mut min, mut max), p| {
                for axis in 0..2 {
                    min[axis] = min[axis].min(p[axis]);
                    max[axis] = max[axis].max(p[axis]);
                }
                (min, max)
            },
        )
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

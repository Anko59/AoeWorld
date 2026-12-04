use super::*;
use aoe_core::EntityId;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn animation_prefetch_waits_for_a_presented_gameplay_scene() {
    let scene = Rc::new(());
    let mut cache = RenderFrameCache::default();
    assert!(!cache.prefetch_ready());
    cache.record_success(&scene, &art(), &[], &[], false, 0, camera());
    assert!(
        !cache.prefetch_ready(),
        "an empty startup frame is not a landscape"
    );
    cache.record_success(
        &scene,
        &art(),
        &[unit([1.0, 2.0], false, false)],
        &[],
        false,
        0,
        camera(),
    );
    assert!(cache.prefetch_ready());
    cache.invalidate();
    assert!(
        cache.prefetch_ready(),
        "keep playing on the previous complete frame"
    );
    cache.clear();
    assert!(!cache.prefetch_ready());
}

#[wasm_bindgen_test]
fn cold_native_admission_preserves_source_order_within_both_priority_groups() {
    let mut art = art();
    art.resident = vec![Some(aoe_rendering::AtlasAddress::WHITE); 256];
    let substitutes: Vec<_> = (1..=256)
        .map(|id| (id, if id % 3 == 0 { 0 } else { id }, true))
        .collect();
    let coverage = NativeCoverage::new(&art, &substitutes);
    let input: Vec<_> = (1..=300).rev().collect();
    let expected: Vec<_> = input
        .iter()
        .copied()
        .filter(|id| *id > 256 || id % 3 == 0)
        .chain(input.iter().copied().filter(|id| *id <= 256 && id % 3 != 0))
        .collect();
    let mut required = input;
    coverage.prioritize(&mut required);
    assert_eq!(required, expected);
}

#[wasm_bindgen_test]
fn native_coverage_holds_the_frame_until_every_visible_layer_has_pixels() {
    let mut art = art();
    let address = aoe_rendering::AtlasAddress::WHITE;
    art.resident = vec![None, None, Some(address), Some(address)];
    let partial = NativeCoverage::new(&art, &[(1, 3, true), (2, 0, true)]);
    assert!(!partial.ready(&art, &[1, 2]));
    let covered = NativeCoverage::new(&art, &[(1, 3, true), (2, 4, true)]);
    assert!(covered.ready(&art, &[1, 2]));
    assert_eq!(covered.keep, [3, 4]);
    art.resident[3] = None;
    assert!(
        !covered.ready(&art, &[1, 2]),
        "stale addresses cannot qualify a frame"
    );
    art.resident[1] = Some(address);
    assert!(
        partial.ready(&art, &[1, 2]),
        "newly uploaded current cells supersede a cold substitute"
    );
    let shared = NativeCoverage::new(&art, &[(1, 3, true), (1, 0, true)]);
    assert!(
        !shared.ready(&art, &[1]),
        "all semantic users of a shared cell need a representation"
    );
}

#[wasm_bindgen_test]
fn cold_transients_leave_a_complete_world_drawable_and_keep_warm_cells_pinned() {
    let mut art = art();
    art.resident = vec![Some(aoe_rendering::AtlasAddress::WHITE), None, None];
    let coverage = NativeCoverage::new(&art, &[(1, 1, true), (2, 1, false), (3, 0, false)]);
    assert!(coverage.ready(&art, &[1]));
    assert_eq!(coverage.keep, [1]);
}

#[wasm_bindgen_test]
fn art_invalidation_preserves_picking_until_a_complete_replacement_is_presented() {
    let scene = Rc::new(());
    let old = unit([1.0, 2.0], false, false);
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art(), &[old], &[], false, 0, camera());
    cache.invalidate();
    assert_eq!(cache.position(old.id), Some(old.position));
    assert!(cache.needs_render(&scene, &art(), &[old], &[], false, 0, camera()));
    let next = unit([1.5, 2.0], false, false);
    assert_eq!(cache.position(next.id), Some(old.position));
    cache.record_success(&scene, &art(), &[next], &[], false, 0, camera());
    assert_eq!(cache.position(next.id), Some(next.position));
    assert!(!cache.needs_render(&scene, &art(), &[next], &[], false, 0, camera()));
}

#[wasm_bindgen_test]
fn changing_only_a_resources_hover_mode_invalidates_the_presented_frame() {
    let scene = Rc::new(());
    let mut node = resource(7);
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art(), &[], &[node], false, 0, camera());
    for mode in [1, 2, 0] {
        node.highlight = mode;
        assert!(cache.needs_render(&scene, &art(), &[], &[node], false, 0, camera()));
        cache.record_success(&scene, &art(), &[], &[node], false, 0, camera());
        assert!(!cache.needs_render(&scene, &art(), &[], &[node], false, 0, camera()));
    }
}

#[wasm_bindgen_test]
fn a_stationary_units_contour_colour_change_invalidates_its_presented_frame() {
    let scene = Rc::new(());
    let mut actor = unit([1.0, 2.0], false, false);
    actor.visual = actor.visual.with_owner(Some([65, 145, 245]), false, true);
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art(), &[actor], &[], false, 0, camera());
    assert!(!cache.needs_render(&scene, &art(), &[actor], &[], false, 0, camera()));
    actor.visual = actor.visual.with_owner(Some([245, 65, 65]), true, true);
    assert!(cache.needs_render(&scene, &art(), &[actor], &[], false, 0, camera()));
}

fn unit(position: [f64; 2], selected: bool, moving: bool) -> SceneUnit {
    SceneUnit {
        kind: Default::default(),
        id: EntityId(7),
        position,
        visual: aoe_rendering::SceneUnitVisual::new(moving).with_selected(selected),
        facing: 2,
        elevation_meters: 1.0,
    }
}

fn resource(id: u64) -> SceneResource {
    SceneResource {
        highlight: 0,
        id,
        position: [3.5, 4.5],
        kind: 1,
        visual_variant: 0,
        visual_family: 0,
        elevation_meters: 1.0,
    }
}

#[wasm_bindgen_test]
fn picking_uses_only_successfully_presented_positions_until_reset() {
    let scene = Rc::new(());
    let units = [unit([1.0, 2.0], false, true)];
    let mut cache = RenderFrameCache::default();
    assert_eq!(cache.position(EntityId(7)), None);
    cache.record_success(&scene, &art(), &units, &[], false, 0, camera());
    assert_eq!(cache.position(EntityId(7)), Some([1.0, 2.0]));
    assert!(cache.needs_render(
        &scene,
        &art(),
        &[unit([1.5, 2.0], false, true)],
        &[],
        false,
        0,
        camera()
    ));
    // Failed or throttled frames cannot move hitboxes ahead of their pixels.
    assert_eq!(cache.position(EntityId(7)), Some([1.0, 2.0]));
    cache.clear();
    assert_eq!(cache.position(EntityId(7)), None);
}

#[wasm_bindgen_test]
fn stationary_fish_keep_the_animation_clock_live() {
    let scene = Rc::new(());
    let fish = SceneResource {
        kind: 0,
        visual_family: 5,
        ..resource(9)
    };
    let mut art = art();
    for (family, period, count) in [(5, 300, 17), (6, 900, 7)] {
        let fish = SceneResource {
            visual_family: family,
            ..fish
        };
        art.fishing[usize::from(family == 6)] = vec![art.walking[0]; count];
        let mut cache = RenderFrameCache::default();
        cache.record_success(&scene, &art, &[], &[fish], false, 0, camera());
        for tick in 1..period {
            assert!(!cache.needs_render(&scene, &art, &[], &[fish], false, tick, camera()));
        }
        assert!(cache.needs_render(&scene, &art, &[], &[fish], false, period, camera()));
        assert!(!cache.needs_render(&scene, &art, &[], &[fish], false, period * count, camera()));
    }
}

#[wasm_bindgen_test]
fn missing_static_and_offscreen_fish_art_ignore_animation_ticks() {
    let scene = Rc::new(());
    for family in [5, 6] {
        for (count, position) in [(0, [3.5, 4.5]), (1, [3.5, 4.5]), (7, [10000.0; 2])] {
            let mut art = art();
            art.fishing[usize::from(family == 6)] = vec![art.walking[0]; count];
            let fish = SceneResource {
                kind: 0,
                visual_family: family,
                position,
                ..resource(9)
            };
            let mut cache = RenderFrameCache::default();
            cache.record_success(&scene, &art, &[], &[fish], false, 0, camera());
            assert!(!cache.needs_render(&scene, &art, &[], &[fish], false, 9, camera()));
        }
    }
}

#[wasm_bindgen_test]
fn unchanged_static_frame_ignores_animation_clock() {
    let scene = Rc::new(());
    let units = [unit([1.0, 2.0], false, false)];
    let resources = [resource(9)];
    let mut cache = RenderFrameCache::default();

    assert!(cache.needs_render(&scene, &art(), &units, &resources, false, 10, camera()));
    cache.record_success(&scene, &art(), &units, &resources, false, 10, camera());
    assert!(!cache.needs_render(&scene, &art(), &units, &resources, false, 11, camera()));
}

#[wasm_bindgen_test]
fn deselection_can_repaint_the_last_frame_while_new_art_is_loading() {
    let scene = Rc::new(());
    let mut cache = RenderFrameCache::default();
    let selected = unit([1.0, 2.0], true, false);
    let resources = [resource(9)];
    cache.record_success(&scene, &art(), &[selected], &resources, true, 42, camera());

    let repaint = cache
        .cleared_selection()
        .expect("displayed selection rings");
    assert!(Rc::ptr_eq(&repaint.scene, &scene));
    assert_eq!(repaint.units[0].position, selected.position);
    assert!(!repaint.units[0].visual.selected());
    assert!(repaint.resources == resources);
    assert_eq!(repaint.animation, 42);
    assert!(repaint.grid);
    assert!(cache.unit(selected.id).unwrap().visual.selected());

    cache.record_success(
        &scene,
        &art(),
        &repaint.units,
        &resources,
        true,
        42,
        camera(),
    );
    assert!(cache.cleared_selection().is_none());
}

#[wasm_bindgen_test]
fn scene_replacement_retries_and_releases_the_previous_scene() {
    let first = Rc::new(());
    let second = Rc::new(());
    let mut cache = RenderFrameCache::default();
    let units = [];
    let resources = [];

    assert!(cache.needs_render(&first, &art(), &units, &resources, false, 0, camera()));
    // A failed render does not update the successful-frame cache.
    assert!(cache.needs_render(&first, &art(), &units, &resources, false, 0, camera()));
    cache.record_success(&first, &art(), &units, &resources, false, 0, camera());
    assert!(cache.needs_render(&second, &art(), &units, &resources, false, 0, camera()));
    cache.record_success(&second, &art(), &units, &resources, false, 0, camera());
    assert_eq!(Rc::strong_count(&first), 1);
}

#[wasm_bindgen_test]
fn unit_selection_movement_resources_grid_and_moving_animation_invalidate() {
    let scene = Rc::new(());
    let idle = [unit([1.0, 2.0], false, false)];
    let resources = [resource(9), resource(10)];
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art(), &idle, &resources, false, 0, camera());

    assert!(cache.needs_render(
        &scene,
        &art(),
        &[unit([2.0, 2.0], false, false)],
        &resources,
        false,
        0,
        camera()
    ));
    assert!(cache.needs_render(
        &scene,
        &art(),
        &[unit([1.0, 2.0], true, false)],
        &resources,
        false,
        0,
        camera()
    ));
    assert!(cache.needs_render(&scene, &art(), &idle, &[resource(10)], false, 0, camera()));
    assert!(cache.needs_render(&scene, &art(), &idle, &resources, true, 0, camera()));

    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    art.actors[71] = vec![art.walking[0]; 32];
    let mut actor = unit([1.0, 2.0], false, true);
    actor.kind = aoe_rendering::SceneUnitKind::ScoutWalk;
    cache.record_success(&scene, &art, &[actor], &resources, false, 5, camera());
    assert!(!cache.needs_render(&scene, &art, &[actor], &resources, false, 6, camera()));
    actor = actor.with_actor_frame(1 << 4);
    assert!(cache.needs_render(&scene, &art, &[actor], &resources, false, 6, camera()));
}

#[wasm_bindgen_test]
fn a_working_villager_marker_does_not_invalidate_on_animation_ticks() {
    let scene = Rc::new(());
    let mut worker = unit([1.0, 2.0], false, false);
    worker.kind = aoe_rendering::SceneUnitKind::VillagerChopping;
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art(), &[worker], &[], false, 0, camera());
    assert!(!cache.needs_render(&scene, &art(), &[worker], &[], false, 1, camera()));
}

fn art() -> aoe_rendering::GameArt {
    let frame = aoe_rendering::GameFrame {
        stream: 0,
        atlas: aoe_rendering::AtlasAddress {
            page: 0,
            uv: [0.0; 4],
        },
        size: [24.0, 45.0],
        anchor: [12.0, 40.0],
    };
    aoe_rendering::GameArt {
        resident: Vec::new(),
        resident_shadows: Vec::new(),
        building_clocks: Vec::new(),
        environment: Vec::new(),
        actors: Vec::new(),
        actor_rows: Vec::new(),
        buildings: std::array::from_fn(|_| Vec::new()),
        village: Default::default(),
        fishing: Default::default(),
        compositions: Vec::new(),
        foundation: Default::default(),
        walking: vec![frame; 50],
        standing: vec![frame; 50],
        grass: vec![],
        terrain: Default::default(),
        terrain_topology: [None; 12],
        water_depth: Default::default(),
        resources: Default::default(),
        tree_shadows: vec![],
        tree_families: Default::default(),
        scenery: Default::default(),
    }
}

#[wasm_bindgen_test]
fn native_chopping_invalidates_only_when_the_visible_packed_phase_changes() {
    let scene = Rc::new(());
    let mut worker = unit([1.0, 2.0], false, false);
    worker.kind = aoe_rendering::SceneUnitKind::ChopperWork;
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    art.actors[137] = vec![art.walking[0]; 32];
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art, &[worker], &[], false, 0, camera());
    assert!(!cache.needs_render(&scene, &art, &[worker], &[], false, 1, camera()));
    worker = worker.with_actor_frame(1 << 4);
    assert!(cache.needs_render(&scene, &art, &[worker], &[], false, 1, camera()));
    cache.record_success(&scene, &art, &[worker], &[], false, 1, camera());
    worker = worker.with_actor_frame(0);
    assert!(cache.needs_render(&scene, &art, &[worker], &[], false, 2, camera()));
}

#[wasm_bindgen_test]
fn offscreen_native_chopping_does_not_request_animation_frames() {
    let mut worker = unit([10000.0; 2], false, false);
    worker.kind = aoe_rendering::SceneUnitKind::ChopperWork;
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    art.actors[137] = vec![art.walking[0]; 32];
    let key = |u| aoe_rendering::scene_unit_render_key(&art, u, camera());
    assert!(
        key(worker) == key(worker.with_actor_frame((u16::from(worker.facing) & 15) | (1 << 4)))
    );
    worker.position = [1.0, 2.0];
    assert!(
        key(worker) != key(worker.with_actor_frame((u16::from(worker.facing) & 15) | (1 << 4)))
    );
    worker.position = [10000.0; 2];
    assert!(
        key(worker) == key(worker.with_actor_frame((u16::from(worker.facing) & 15) | (1 << 4)))
    );
}

fn camera() -> SceneCamera {
    SceneCamera {
        center: [1.0, 2.0],
        zoom: 1.0,
        viewport: [1280.0, 720.0],
        focus_elevation_meters: 0.0,
    }
}

#[wasm_bindgen_test]
fn actor_phase_does_not_invalidate_without_visible_animated_art() {
    let scene = Rc::new(());
    let mut actor = unit([1.0, 2.0], false, false);
    actor.kind = aoe_rendering::SceneUnitKind::actor(0);
    let mut art = art();
    for frames in [vec![], vec![art.walking[0]; 16], vec![art.walking[0]; 32]] {
        art.actors = vec![frames];
        for position in [[1.0, 2.0], [10000.0, 10000.0]] {
            actor.position = position;
            actor.facing = 2;
            let mut cache = RenderFrameCache::default();
            cache.record_success(&scene, &art, &[actor], &[], false, 0, camera());
            actor.facing = 2 | (1 << 4);
            let visible_animation = art.actors[0].len() == 32 && position == [1.0, 2.0];
            assert_eq!(
                cache.needs_render(&scene, &art, &[actor], &[], false, 1, camera()),
                visible_animation,
                "frames={}, position={position:?}",
                art.actors[0].len()
            );
        }
    }
}

#[wasm_bindgen_test]
fn visible_actor_phase_and_offscreen_actor_state_still_invalidate() {
    let scene = Rc::new(());
    let mut actor = unit([10000.0, 10000.0], false, false);
    actor.kind = aoe_rendering::SceneUnitKind::actor(0);
    let mut art = art();
    art.actors = vec![vec![art.walking[0]; 32]];
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art, &[actor], &[], false, 0, camera());
    actor.facing = 3;
    assert!(cache.needs_render(&scene, &art, &[actor], &[], false, 0, camera()));
    actor.position = [1.0, 2.0];
    cache.record_success(&scene, &art, &[actor], &[], false, 0, camera());
    assert!(!cache.needs_render(&scene, &art, &[actor], &[], false, 1, camera()));
    actor.facing |= 1 << 4;
    assert!(cache.needs_render(&scene, &art, &[actor], &[], false, 1, camera()));
}

#[wasm_bindgen_test]
fn offscreen_actor_phase_does_not_invalidate_even_with_real_frames() {
    let scene = Rc::new(());
    let mut actor = unit([10000.0, 10000.0], false, false);
    actor.kind = aoe_rendering::SceneUnitKind::actor(0);
    let mut art = art();
    art.actors = vec![vec![art.walking[0]; 32]];
    let mut cache = RenderFrameCache::default();
    cache.record_success(&scene, &art, &[actor], &[], false, 0, camera());
    actor.facing |= 1 << 4;
    assert!(!cache.needs_render(&scene, &art, &[actor], &[], false, 1, camera()));
}

#[path = "tests/picking.rs"]
mod picking_tests;

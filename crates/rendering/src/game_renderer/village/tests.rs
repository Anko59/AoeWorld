use super::*;
use aoe_core::EntityId;
use wasm_bindgen_test::wasm_bindgen_test;
mod barriers;
mod native_roster;
mod nature_art;
mod residency;

#[wasm_bindgen_test]
fn fish_sprites_animate_at_their_sampled_native_period() {
    let mut art = art();
    let fish = SceneResource {
        highlight: 0,
        id: 0,
        position: [0.5; 2],
        kind: 0,
        visual_variant: 0,
        visual_family: 5,
        elevation_meters: 0.0,
    };
    art.fishing[0] = art.village[1][..17].to_vec();
    art.fishing[1] = art.village[1][..7].to_vec();
    for (family, period) in [(5, 300), (6, 900)] {
        let resource = SceneResource {
            visual_family: family,
            ..fish
        };
        let frame_at = |clock| {
            world_sprite_frames(&art, &[], &[resource], &[], camera(), clock)
                .last()
                .unwrap()
                .1
                .atlas
        };
        assert_eq!(frame_at(0), frame_at(period - 1));
        assert_ne!(frame_at(0), frame_at(period));
    }
}

pub(super) fn art() -> GameArt {
    let frame = |number| GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 2,
            uv: [number as f32 / 4096.0, 0.0, 0.01, 0.01],
        },
        size: [24.0, 45.0],
        anchor: [12.0, 40.0],
    };
    GameArt {
        pick_masks: Default::default(),
        resident: Vec::new(),
        resident_shadows: Vec::new(),
        building_clocks: Vec::new(),
        environment: Default::default(),
        actors: Vec::new(),
        actor_rows: Vec::new(),
        buildings: std::array::from_fn(|_| Vec::new()),
        village: std::array::from_fn(|group| {
            (0..75)
                .step_by(if group == 0 { 15 } else { 1 })
                .map(|index| frame(group * 100 + index))
                .collect()
        }),
        fishing: Default::default(),
        compositions: vec![crate::BuildingArt {
            unit_id: 109,
            footprint: [4.0; 2],
            foundation_material: Some(2),
            parts: (0..8)
                .map(|group| crate::BuildingPart {
                    frame: frame(500 + group),
                    animation: Vec::new(),
                    angles: 1,
                    replay_delay: 0.0,
                    frame_rate: 0.0,
                    offset: [group as f32 * 3.0, group as f32 * -5.0],
                    depth: 0.0,
                })
                .collect(),
            states: Vec::new(),
            construction: Vec::new(),
            damage: Vec::new(),
        }],
        foundation: Default::default(),
        walking: vec![frame(900); 50],
        standing: vec![frame(901); 5],
        grass: Vec::new(),
        terrain: Default::default(),
        terrain_topology: [None; 16],
        water_depth: Default::default(),
        resources: Default::default(),
        tree_shadows: Vec::new(),
        tree_families: Default::default(),
        scenery: Default::default(),
    }
}
pub(super) fn camera() -> SceneCamera {
    SceneCamera {
        center: [0.5; 2],
        zoom: 1.0,
        viewport: [800.0, 600.0],
        focus_elevation_meters: 0.0,
    }
}
pub(super) fn unit(kind: SceneUnitKind) -> SceneUnit {
    SceneUnit {
        kind,
        id: EntityId(2),
        position: [0.5; 2],
        visual: crate::SceneUnitVisual::new(false).with_selected(false),
        facing: 0,
        elevation_meters: 0.0,
    }
}

#[wasm_bindgen_test]
fn town_center_composes_eight_native_parts_or_one_fallback_marker() {
    let mut art = art();
    let u = unit(SceneUnitKind::TownCenter);
    let frames = super::super::world_sprite_frames(&art, &[], &[], &[u], camera(), 0);
    assert_eq!(frames.len(), 8);
    assert_eq!(frames[0].1.atlas.uv[0], 500.0 / 4096.0);
    let main = frames
        .iter()
        .find(|f| f.1.atlas.uv[0] == 500.0 / 4096.0)
        .unwrap();
    for (source, offset) in [(501.0, -5.0), (504.0, -20.0)] {
        let roof = frames
            .iter()
            .find(|f| f.1.atlas.uv[0] == source / 4096.0)
            .unwrap();
        assert!((main.1.anchor[1] - roof.1.anchor[1] - offset * 4.0 / 3.0).abs() < 0.001);
    }
    art.compositions[0].parts.clear();
    let frames = super::super::world_sprite_frames(&art, &[], &[], &[u], camera(), 0);
    assert_eq!(frames.len(), 1);
}

#[wasm_bindgen_test]
fn native_town_center_front_overhang_clears_its_flat_footprint() {
    let mut art = art();
    art.compositions[0].parts[0].frame.size = [195.0, 200.0];
    art.compositions[0].parts[0].frame.anchor = [103.0, 136.0];
    let unit = unit(SceneUnitKind::TownCenter);
    let frames = super::super::world_sprite_frames(&art, &[], &[], &[unit], camera(), 0);
    let (_, frame, depth, _) = frames
        .iter()
        .find(|(_, frame, _, _)| frame.atlas.uv[0] == 500.0 / 4096.0)
        .unwrap();
    let foreground = unit.position[0]
        + unit.position[1]
        + f64::from(frame.size[1] - frame.anchor[1]) / (aoe_core::ISO_TILE_HEIGHT / 2.0);
    assert!(
        *depth > foreground,
        "native front columns and foundation must clear flat ground"
    );
}

#[wasm_bindgen_test]
fn town_center_preserves_the_pack_order_for_overlapping_native_parts() {
    let art = art();
    let frames = super::super::world_sprite_frames(
        &art,
        &[],
        &[],
        &[unit(SceneUnitKind::TownCenter)],
        camera(),
        0,
    );
    for (index, part) in art.compositions[0].parts.iter().enumerate() {
        assert_eq!(frames[index].1.atlas, part.frame.atlas);
        assert!(
            (frames[index].1.anchor[1] - (part.frame.anchor[1] - part.offset[1]) * 4.0 / 3.0).abs()
                < 0.001
        );
    }
}

#[wasm_bindgen_test]
fn building_ground_is_darkened_on_the_shared_surface_without_extra_layers() {
    let art = art();
    let terrain = (-6..6)
        .flat_map(|y| {
            (-6..6).map(move |x| SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: 0,
                elevation_meters: 0.0,
                surface: SceneTerrainSurface::flat(0.0),
                appearance: None,
            })
        })
        .collect::<Vec<_>>();
    let camera = camera();
    let surfaces = crate::projected_surface_triangles(&terrain, camera);
    let layers = crate::game_renderer::world_layers::direct_world_layers(
        surfaces.clone(),
        &art,
        &terrain,
        &[],
        &[unit(SceneUnitKind::TownCenter)],
        camera,
        0,
    );
    assert_eq!(
        layers
            .iter()
            .filter(|layer| matches!(layer, WorldLayer::Surface(_)))
            .count(),
        surfaces.len()
    );
    let changed = layers
        .iter()
        .filter_map(|layer| match layer {
            WorldLayer::Surface(face) => Some(face),
            _ => None,
        })
        .filter(|after| {
            let before = surfaces
                .iter()
                .find(|b| (0..3).all(|i| b.points[i].screen == after.points[i].screen))
                .expect("every drawn face comes from a surface");
            for (after, before) in after.points.iter().zip(before.points) {
                assert_eq!(after.world, before.world, "wear preserves the ground depth");
            }
            assert!(
                after
                    .color
                    .iter()
                    .zip(before.color)
                    .all(|(after, before)| *after <= before)
            );
            let center =
                [0, 1].map(|axis| before.points.iter().map(|p| p.world[axis]).sum::<f64>() / 3.0);
            if center
                .into_iter()
                .any(|coordinate| (coordinate - 0.5).abs() >= 3.4)
            {
                assert_eq!(
                    after.color, before.color,
                    "ground outside the footprint halo is untouched"
                );
            }
            after.color != before.color
        })
        .count();
    assert!(
        changed > 0,
        "a building must wear the terrain below and around its footprint"
    );
}

#[wasm_bindgen_test]
fn construction_stages_and_finished_building_select_native_frames() {
    assert_eq!(
        std::mem::size_of::<SceneUnit>(),
        32,
        "building roles preserve the frame unit layout budget"
    );
    let mut art = art();
    let mut stages = Vec::new();
    for i in 0..3 {
        let mut frame = art.village[0][0];
        frame.atlas.uv[0] = 0.1 + i as f32 * 0.1;
        stages.push(frame);
    }
    art.buildings[10] = stages;
    art.buildings[1] = vec![art.village[1][0]];
    for (progress, slot, expected) in [
        (0_u16, 10, 0.1),
        (500, 10, 0.2),
        (999, 10, 0.3),
        (1000, 1, art.village[1][0].atlas.uv[0]),
    ] {
        let mut u = unit(SceneUnitKind::building(slot));
        u.facing = (u32::from(progress) * 3 / 1000).min(2) as u8;
        let mut emitted = Vec::new();
        building(&art, u, camera(), 0, &mut |entry| emitted.push(entry));
        assert_eq!(emitted.len(), 1);
        assert!((emitted[0].1.atlas.uv[0] - expected).abs() < 0.0001);
        assert_eq!(u.kind.building_side(), Some(2.0));
    }
    let mut emitted = Vec::new();
    building(
        &art,
        unit(SceneUnitKind::building(5)),
        camera(),
        0,
        &mut |entry| emitted.push(entry),
    );
    assert!(emitted.is_empty(), "a farm is ground, not a billboard");
}

#[wasm_bindgen_test]
fn farm_has_textured_ground_even_before_map_chunks_arrive() {
    let mut art = art();
    art.buildings[5] = vec![art.village[0][0]];
    let farm = unit(SceneUnitKind::building(5));
    let layers = crate::game_renderer::world_layers::direct_world_layers(
        std::iter::empty(),
        &art,
        &[],
        &[],
        &[farm],
        camera(),
        0,
    );
    assert!(
        layers
            .iter()
            .any(|l| matches!(l,WorldLayer::Surface(t) if t.texture_uv.is_some()))
    );
    assert!(
        !layers
            .iter()
            .any(|l| matches!(l, WorldLayer::Sprite(_, _, _, _))),
        "farm texture belongs to ground triangles"
    );
}

#[wasm_bindgen_test]
fn layered_mill_composes_static_body_and_every_sail_frame_and_culls_animation() {
    let mut art = art();
    art.buildings[4] = (0..44)
        .map(|i| {
            let mut f = art.village[0][0];
            f.atlas.uv[0] = i as f32 / 4096.0;
            f
        })
        .collect();
    let mut mill = unit(SceneUnitKind::Mill);
    mill.id = EntityId(0); // Starts with the page clock.
    for tick in 0..86 {
        let mut emitted = Vec::new();
        building(&art, mill, camera(), tick * 100, &mut |entry| {
            emitted.push(entry)
        });
        assert_eq!(emitted.len(), 2);
        assert_eq!(emitted[0].1.atlas.uv[0], 0.0);
        assert_eq!(emitted[1].1.atlas.uv[0], (1 + tick % 43) as f32 / 4096.0);
    }
    assert!(crate::scene_unit_animates(&art, mill, camera()));
    let mut offscreen = mill;
    offscreen.position = [1000.0; 2];
    assert!(!crate::scene_unit_animates(&art, offscreen, camera()));
}

#[wasm_bindgen_test]
fn stone_wall_and_gate_slots_round_trip_with_gate_footprints() {
    for slot in 71..=73 {
        let kind = SceneUnitKind::building(slot);
        assert_eq!(kind.building_slot(), Some(slot));
        assert_eq!(kind.building_id(), Some(if slot == 71 { 117 } else { 490 }));
        assert!(!kind.is_foundation());
        assert_eq!(
            kind.building_side(),
            Some(if slot < 72 { 1.0 } else { 4.0 })
        );
    }
}

#[wasm_bindgen_test]
fn feudal_building_roles_and_actor_groups_do_not_overlap() {
    for slot in (0..=44).filter(|slot| *slot != 22) {
        let kind = SceneUnitKind::building(slot);
        assert_eq!(kind.building_slot(), Some(slot));
        assert_eq!(kind.actor_slot(), None);
    }
    for slot in 0..50_u8 {
        let kind = SceneUnitKind::actor(u16::from(slot));
        assert_eq!(kind.actor_slot(), Some(usize::from(slot)));
        assert_eq!(kind.building_slot(), None);
    }
}

/// The DAT farm has no construction graphic: a farm being built is drawn as
/// its own ground (slot 5 emits no sprite), never the 3x3 scaffolding.
#[wasm_bindgen_test]
fn a_farm_under_construction_draws_no_scaffolding() {
    let farm = SceneUnitKind::foundation(50);
    assert_eq!(farm, SceneUnitKind::ConstructionFarm);
    assert_eq!(farm.building_slot(), Some(5));
    assert_eq!(SceneUnitKind::foundation(12).building_slot(), Some(11));
    let mut emitted = 0;
    sprite_building(
        &art(),
        SceneUnit {
            kind: farm,
            id: EntityId(1),
            position: [10.5; 2],
            visual: crate::SceneUnitVisual::new(false).with_selected(false),
            facing: 0,
            elevation_meters: 0.0,
        },
        SceneCamera {
            center: [10.5; 2],
            zoom: 1.0,
            viewport: [512.0; 2],
            focus_elevation_meters: 0.0,
        },
        0,
        &mut |frame, _, _, _| frame,
        &mut |_| emitted += 1,
    );
    assert_eq!(emitted, 0);
}

#[path = "tests/siege.rs"]
mod siege;

#[wasm_bindgen_test]
fn destruction_clocks_keep_first_match_across_shuffled_updates_and_expiry() {
    let mut art = art();
    art.set_building_clocks([(u32::MAX, 1.5), (9, 8.0), (0, 7.0), (9, 4.0)].into_iter());
    assert_eq!(art.building_elapsed(0), 7.0);
    assert_eq!(art.building_elapsed(8), 0.0);
    assert_eq!(art.building_elapsed(9), 8.0);
    assert_eq!(art.building_elapsed(u32::MAX), 1.5);
    art.set_building_clocks([(9, 4.0)].into_iter());
    assert_eq!(art.building_elapsed(9), 4.0);
    assert_eq!(art.building_elapsed(u32::MAX), 0.0);
    art.set_building_clocks(std::iter::empty());
    assert_eq!(art.building_elapsed(9), 0.0);
}

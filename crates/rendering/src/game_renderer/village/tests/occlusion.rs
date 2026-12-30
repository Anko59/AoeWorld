use super::ground_art_tests::ground;
use super::tests::{art, unit};
use super::*;
use aoe_core::EntityId;
use wasm_bindgen_test::wasm_bindgen_test;

pub(super) fn art_with_archers() -> GameArt {
    let mut art = art();
    art.actors = vec![Vec::new(); 135];
    for (pose, size, anchor) in [
        (SceneUnitKind::ArcherStand, [20.0, 40.0], [10.0, 40.0]),
        // A tall decay frame reaches far below its hotspot, as the Scout's does.
        (SceneUnitKind::ArcherDie, [180.0, 160.0], [90.0, 120.0]),
    ] {
        art.actors[pose.actor_slot().unwrap()] = (0..16)
            .map(|i| GameFrame {
                stream: 0,
                atlas: crate::AtlasAddress::new(8, [i as f32 / 2048.0, 0.0, 0.01, 0.02]),
                size,
                anchor,
            })
            .collect();
    }
    art
}

pub(super) fn camera() -> SceneCamera {
    SceneCamera {
        center: [10.5; 2],
        ..super::tests::camera()
    }
}

/// Sort depths of the standing parts; ground art lies on the terrain plane.
pub(super) fn depths(frames: &[(Sprite, GameFrame, f64, u64)], id: u64) -> Vec<f64> {
    frames
        .iter()
        .filter(|f| f.3 == id && f.0.pages[3] & Sprite::GROUND == 0)
        .map(|f| f.2)
        .collect()
}

pub(super) fn actor(kind: SceneUnitKind, id: u32, position: [f64; 2]) -> SceneUnit {
    let mut actor = unit(kind);
    actor.id = EntityId(id);
    actor.position = position;
    actor
}

#[wasm_bindgen_test]
fn flat_ground_orders_living_actors_by_feet_even_with_different_hotspots() {
    let mut art = art_with_archers();
    let tall = SceneUnitKind::ArcherWalk;
    art.actors[tall.actor_slot().unwrap()] = vec![
        GameFrame {
            size: [80.0, 130.0],
            anchor: [40.0, 40.0],
            ..art.actors[SceneUnitKind::ArcherStand.actor_slot().unwrap()][0]
        };
        16
    ];
    let back = actor(tall, 12, [10.5; 2]);
    let front = actor(SceneUnitKind::ArcherStand, 11, [10.65; 2]);
    assert_draws_in_front(&art, back, front);
}

#[wasm_bindgen_test]
fn gentle_slope_orders_living_actors_by_screen_feet_at_any_base_elevation() {
    let art = art_with_archers();
    for level in [0.0, 18.0] {
        let mut back = actor(SceneUnitKind::ArcherStand, 12, [10.5; 2]);
        let mut front = actor(SceneUnitKind::ArcherStand, 11, [10.7; 2]);
        back.elevation_meters = level + 0.35;
        front.elevation_meters = level;
        assert_draws_in_front(&art, back, front);
    }
}

#[wasm_bindgen_test]
fn shared_building_clearance_cannot_turn_actor_order_into_an_id_tie() {
    let art = art_with_archers();
    let hall = actor(SceneUnitKind::TownCenter, 1, [10.5; 2]);
    let back = actor(SceneUnitKind::ArcherStand, 12, [12.6, 8.6]);
    let front = actor(SceneUnitKind::ArcherStand, 11, [12.7, 8.7]);
    assert_draws_in_front_with(&art, back, front, &[hall]);
}

#[wasm_bindgen_test]
fn a_corpse_upslope_cannot_turn_actor_order_into_an_id_tie() {
    let art = art_with_archers();
    let mut corpse = actor(SceneUnitKind::ArcherDie, 10, [10.12, 10.68]);
    corpse.elevation_meters = 0.88;
    let mut back = actor(SceneUnitKind::ArcherStand, 12, [10.77, 10.61]);
    back.elevation_meters = 0.23;
    let mut front = actor(SceneUnitKind::ArcherStand, 11, [10.86, 10.74]);
    front.elevation_meters = 0.14;
    assert_draws_in_front_with(&art, back, front, &[corpse]);
}

fn assert_draws_in_front(art: &GameArt, back: SceneUnit, front: SceneUnit) {
    assert_draws_in_front_with(art, back, front, &[]);
}

fn assert_draws_in_front_with(
    art: &GameArt,
    back: SceneUnit,
    front: SceneUnit,
    world: &[SceneUnit],
) {
    let camera = SceneCamera {
        focus_elevation_meters: f64::from(front.elevation_meters),
        ..camera()
    };
    let projection = aoe_core::Camera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: camera.focus_elevation_meters,
    };
    let feet = |unit: SceneUnit| {
        projection
            .world_to_screen_at_height(unit.position, f64::from(unit.elevation_meters))
            .y
    };
    assert!(feet(front) > feet(back));
    let owned = |mut unit: SceneUnit, player| {
        unit.visual = unit.visual.with_player(
            Some(aoe_core::PlayerId(player)),
            aoe_core::PlayerId(0),
            crate::PLAYER_COLOURS[0],
            player == 0,
        );
        unit
    };
    let back = owned(back, 1);
    let front = owned(front, 0);
    for units in [[front, back], [back, front]] {
        let mut scene = world.to_vec();
        scene.extend(units);
        let layers = super::super::direct_world_layers([], art, &[], &[], &scene, camera, 0);
        let actors: Vec<_> = layers
            .iter()
            .filter_map(|layer| match layer {
                WorldLayer::Sprite(sprite, _, _, id) if *id == 11 || *id == 12 => {
                    Some((sprite.is_ground(), *id))
                }
                _ => None,
            })
            .collect();
        assert_eq!(actors.len(), 4);
        let mut shadows = [actors[0], actors[1]];
        shadows.sort_unstable();
        assert_eq!(shadows, [(true, 11), (true, 12)]);
        assert_eq!(actors[2..], [(false, 12), (false, 11)]);
    }
}

#[wasm_bindgen_test]
fn an_actor_in_front_of_a_building_is_not_hidden_by_it() {
    let art = art_with_archers();
    let mut hall = unit(SceneUnitKind::TownCenter);
    hall.id = EntityId(1);
    hall.position = [10.5, 10.5];
    let hall_depth = super::super::scene_unit_depth(&art, hall);
    // The footprint spans 8.5..12.5. Beside its right and left front faces the
    // actor's own depth is under the building's flat depth, though it is nearer.
    for position in [[12.8, 9.5], [9.5, 12.8], [12.8, 10.5], [13.0, 8.6]] {
        let walker = actor(SceneUnitKind::ArcherStand, 11, position);
        let frames =
            super::super::world_sprite_frames(&art, &[], &[], &[hall, walker], camera(), 0);
        let drawn = depths(&frames, 11);
        assert!(!drawn.is_empty());
        assert!(
            drawn.iter().all(|d| *d > hall_depth),
            "{position:?} hidden by the building: {drawn:?} vs {hall_depth}"
        );
    }
}

#[wasm_bindgen_test]
fn an_actor_behind_a_building_stays_behind_it() {
    let art = art_with_archers();
    let mut hall = unit(SceneUnitKind::TownCenter);
    hall.id = EntityId(1);
    hall.position = [10.5, 10.5];
    let hall_depth = super::super::scene_unit_depth(&art, hall);
    for position in [[8.0, 10.5], [10.5, 8.0], [8.2, 12.0], [7.0, 7.0]] {
        let walker = actor(SceneUnitKind::ArcherStand, 11, position);
        let frames =
            super::super::world_sprite_frames(&art, &[], &[], &[hall, walker], camera(), 0);
        for depth in depths(&frames, 11) {
            assert!(depth < hall_depth, "{position:?} in front: {depth}");
            assert_eq!(depth, super::super::scene_unit_depth(&art, walker));
        }
    }
}

#[wasm_bindgen_test]
fn a_rectangular_footprint_orders_actors_at_its_short_edge() {
    let mut art = art_with_archers();
    art.compositions[0].footprint = [2.0, 4.0];
    let hall = actor(SceneUnitKind::TownCenter, 1, [10.5; 2]);
    let front = actor(SceneUnitKind::ArcherStand, 11, [11.6, 9.0]);
    let back = actor(SceneUnitKind::ArcherStand, 12, [11.3, 11.8]);
    let frames =
        super::super::world_sprite_frames(&art, &[], &[], &[hall, front, back], camera(), 0);
    let hall = depths(&frames, 1);
    let (front, back) = (depths(&frames, 11), depths(&frames, 12));
    assert!(!hall.is_empty() && !front.is_empty() && !back.is_empty());
    assert!((24.0..24.1).contains(&hall[0]));
    assert!(front.iter().all(|d| *d > hall[0]));
    assert!(back.iter().all(|d| *d < hall[0]));
}

#[wasm_bindgen_test]
fn imported_building_art_keeps_rectangular_footprint_order() {
    let mut art = art_with_archers();
    let slot = art.actors.len();
    art.actors.push(vec![art.village[1][0]]);
    art.actor_rows.resize(slot + 1, 16);
    art.actor_rows[slot] = 1;
    let kind = SceneUnitKind::imported_actor(slot as u16, false, true).unwrap();
    let mut hall = actor(kind, 1, [10.5; 2]);
    hall.visual = hall.visual.with_building_size([2, 4]);
    let front = actor(SceneUnitKind::ArcherStand, 11, [11.6, 9.0]);
    let back = actor(SceneUnitKind::ArcherStand, 12, [11.3, 11.8]);
    let frames =
        super::super::world_sprite_frames(&art, &[], &[], &[hall, front, back], camera(), 0);
    let hall_depth = super::super::scene_unit_depth(&art, hall);
    let (hall, front, back) = (depths(&frames, 1), depths(&frames, 11), depths(&frames, 12));
    assert!(!hall.is_empty() && !front.is_empty() && !back.is_empty());
    assert!((24.0..24.1).contains(&hall_depth));
    assert!(hall.iter().all(|d| *d == hall_depth));
    assert!(front.iter().all(|d| *d > hall_depth));
    assert!(back.iter().all(|d| *d < hall_depth));
}

#[wasm_bindgen_test]
fn an_actor_away_from_a_corpse_keeps_its_ground_depth() {
    let art = art_with_archers();
    let corpse = actor(SceneUnitKind::ArcherDie, 20, [10.5, 10.5]);
    let far = actor(SceneUnitKind::ArcherStand, 21, [8.5, 8.5]);
    let frames = super::super::world_sprite_frames(&art, &[], &[], &[corpse, far], camera(), 0);
    for depth in depths(&frames, 21) {
        assert_eq!(depth, super::super::scene_unit_depth(&art, far));
    }
}

#[wasm_bindgen_test]
fn destruction_keeps_the_footprint_order_and_ruins_lie_flat() {
    let mut art = art_with_archers();
    let mut collapse = art.compositions[0].parts[0].clone();
    collapse.animation = art.village[1][..2].to_vec();
    collapse.frame_rate = 0.1;
    let collapse_uv = collapse.animation[0].atlas.uv;
    let ruin = art.compositions[0].parts[1].clone();
    let ruin_uv = ruin.frame.atlas.uv;
    art.compositions[0].states = vec![(0, vec![collapse]), (1, vec![ruin])];
    for (kind, collapsing, expected_uv) in [
        (SceneUnitKind::TownCenter, true, collapse_uv),
        (SceneUnitKind::RubbleTownCenter, false, ruin_uv),
    ] {
        let mut building = actor(kind, 1, [10.5; 2]);
        building.visual = crate::SceneUnitVisual::new(collapsing);
        let front = actor(SceneUnitKind::ArcherStand, 11, [12.8, 9.5]);
        let back = actor(SceneUnitKind::ArcherStand, 12, [9.5, 8.0]);
        let frames = super::super::world_sprite_frames(
            &art,
            &[],
            &[],
            &[building, front, back],
            camera(),
            0,
        );
        let base = surface_depth([12.5, 12.5, 0.0]);
        let building = depths(&frames, 1);
        assert!(
            frames
                .iter()
                .any(|f| f.3 == 1 && f.1.atlas.uv == expected_uv
                    || f.3 == 1 && f.0.uv[0] == expected_uv[0])
        );
        if !collapsing {
            assert!(building.is_empty(), "ruins lie on the ground");
            assert!(!ground(&frames, 1).is_empty());
            continue;
        }
        assert_eq!(building.len(), 1);
        assert!(building.iter().all(|d| (base..base + 0.1).contains(d)));
        let (front, back) = (depths(&frames, 11), depths(&frames, 12));
        assert!(!front.is_empty() && !back.is_empty());
        assert!(front.iter().all(|d| *d > building[0]));
        assert!(back.iter().all(|d| *d < building[0]));
    }
}

#[wasm_bindgen_test]
fn rock_depth_uses_the_ground_rim_even_with_a_tall_sprite() {
    let mut art = art_with_archers();
    let mut frame = art.village[1][0];
    frame.size = [200.0, 300.0];
    frame.anchor = [95.0, 250.0];
    art.scenery.rocks = vec![frame; 7];
    let rock = SceneResource {
        position: [10.5; 2],
        id: 100,
        kind: SceneResource::ROCK,
        visual_variant: 0,
        visual_family: 0,
        elevation_meters: 0.0,
        highlight: 0,
    };
    let front = actor(SceneUnitKind::ArcherStand, 11, [11.8, 10.5]);
    let back = actor(SceneUnitKind::ArcherStand, 12, [9.0, 10.5]);
    let frames = super::super::world_sprite_frames(&art, &[], &[rock], &[front, back], camera(), 0);
    let rock_depths = depths(&frames, 100);
    assert!(!rock_depths.is_empty());
    assert!((22.9..23.0).contains(&rock_depths[0]));
    assert!(depths(&frames, 11).iter().all(|d| *d > rock_depths[0]));
    assert!(depths(&frames, 12).iter().all(|d| *d < rock_depths[0]));
    art.scenery.rocks[0].anchor[1] -= 30.0;
    let changed = super::super::world_sprite_frames(&art, &[], &[rock], &[], camera(), 0);
    assert_eq!(depths(&changed, 100), rock_depths);
}

#[wasm_bindgen_test]
fn a_native_rock_hides_an_actor_behind_its_near_rim() {
    let mut art = art_with_archers();
    let mut rock_art = art.compositions.pop().unwrap();
    rock_art.unit_id = 623;
    art.environment.push(rock_art);
    let rock = SceneResource {
        position: [10.5; 2],
        id: 100,
        kind: SceneResource::ROCK,
        visual_variant: 0,
        visual_family: 0,
        elevation_meters: 0.0,
        highlight: 0,
    };
    let near = actor(SceneUnitKind::ArcherStand, 11, [11.8, 10.5]);
    let behind = actor(SceneUnitKind::ArcherStand, 12, [10.6, 10.95]);
    let frames =
        super::super::world_sprite_frames(&art, &[], &[rock], &[near, behind], camera(), 0);
    let rock = depths(&frames, 100);
    let (near, behind) = (depths(&frames, 11), depths(&frames, 12));
    assert!(!rock.is_empty() && !near.is_empty() && !behind.is_empty());
    assert!(near.iter().all(|d| *d > rock[0]));
    assert!(behind.iter().all(|d| *d < rock[0]));
}

#[wasm_bindgen_test]
fn contour_coverage_includes_imperial_buildings_and_excludes_decks() {
    let mut art = art();
    for (kind, expected) in [
        (SceneUnitKind::ImperialTownCenter, true),
        (SceneUnitKind::ImperialHouse, true),
        (SceneUnitKind::StoneWall, true),
        (SceneUnitKind::bridge(true, 1), false),
    ] {
        let slot = usize::from(kind.building_slot().unwrap());
        art.buildings[slot] = vec![art.village[1][0]];
        let building = actor(kind, 1, [10.5; 2]);
        let frames = super::super::world_sprite_frames(&art, &[], &[], &[building], camera(), 0);
        let frames: Vec<_> = frames
            .iter()
            .filter(|f| f.0.pages[3] & Sprite::GROUND == 0)
            .collect();
        // A deck is ground art, which covers no body at all.
        assert_eq!(frames.len(), usize::from(expected), "{kind:?}");
        assert!(frames.iter().all(|f| f.0.pages[3] & Sprite::OCCLUDER != 0));
    }
}

#[wasm_bindgen_test]
fn hill_crossings_keep_footprint_order_through_every_building_state() {
    let mut art = art_with_archers();
    let part = art.compositions[0].parts[0].clone();
    art.compositions[0].construction = vec![part.clone()];
    art.compositions[0].states = vec![(1, vec![part])];
    for kind in [SceneUnitKind::TownCenter, SceneUnitKind::foundation(109)] {
        let mut building = actor(kind, 1, [10.5; 2]);
        building.elevation_meters = 2.0;
        for step in 0..=24 {
            let rise = f64::from(step) / 8.0;
            // Travel along the side of the footprint as the terrain rises up
            // to three levels. Screen Y alone reverses the contacts on this slope.
            let mut front = actor(SceneUnitKind::ArcherStand, 11, [12.8, 9.2 + rise / 4.0]);
            front.elevation_meters = (2.0 - rise) as f32;
            let mut back = actor(SceneUnitKind::ArcherStand, 12, [8.2, 11.8 + rise / 8.0]);
            back.elevation_meters = (2.0 + rise) as f32;
            let frames = world_sprite_frames(&art, &[], &[], &[building, front, back], camera(), 0);
            let building = depths(&frames, 1);
            let (front, back) = (depths(&frames, 11), depths(&frames, 12));
            assert!(!building.is_empty() && !front.is_empty() && !back.is_empty());
            assert!(
                front.iter().all(|depth| *depth > building[0])
                    && back.iter().all(|depth| *depth < building[0]),
                "{kind:?} at {rise} levels: {back:?} < {building:?} < {front:?}"
            );
        }
    }
}

#[wasm_bindgen_test]
fn terrain_contact_occludes_units_and_resources_behind_a_one_level_rise() {
    let mut art = art_with_archers();
    art.resources[2] = vec![art.village[1][0]];
    let position = [10.25, 10.5];
    let unit = actor(SceneUnitKind::ArcherStand, 11, position);
    let gold = SceneResource {
        position,
        id: 100,
        kind: 2,
        visual_variant: 0,
        visual_family: 0,
        elevation_meters: 0.0,
        highlight: 0,
    };
    let frames = world_sprite_frames(&art, &[], &[gold], &[unit], camera(), 0);
    let raised = [10.75, 11.0, 1.0];
    let projection = aoe_core::Camera::new(camera().center, camera().viewport);
    assert_eq!(
        projection.world_to_screen_at_height(position, 0.0),
        projection.world_to_screen_at_height([raised[0], raised[1]], raised[2])
    );
    let raised_depth = crate::surface_mesh::surface_render_depth(raised, false);
    for id in [11, 100] {
        let drawn = depths(&frames, id);
        assert!(!drawn.is_empty());
        assert!(
            drawn.iter().all(|d| *d < raised_depth),
            "{id}: {drawn:?} against {raised_depth}"
        );
    }
}

#[wasm_bindgen_test]
fn terrain_contact_occludes_an_actor_behind_a_one_level_cliff_face() {
    let art = art_with_archers();
    let position = [9.75, 10.25];
    let unit = actor(SceneUnitKind::ArcherStand, 11, position);
    let face = [10.0, 10.5, 0.75];
    let projection = aoe_core::Camera::new(camera().center, camera().viewport);
    let foot = projection.world_to_screen_at_height(position, 0.0);
    let edge = projection.world_to_screen_at_height([face[0], face[1]], face[2]);
    assert_eq!(edge.x, foot.x);
    assert_eq!(edge.y, foot.y - 8.0);
    let front = crate::surface_mesh::surface_render_depth(face, true);
    let mut corpse = actor(SceneUnitKind::ArcherDie, 12, [10.0, 10.25]);
    corpse.elevation_meters = 1.0;
    for actors in [&[unit][..], &[unit, corpse][..]] {
        let frames = world_sprite_frames(&art, &[], &[], actors, camera(), 0);
        let drawn = depths(&frames, 11);
        assert!(!drawn.is_empty());
        assert!(
            drawn.iter().all(|d| *d < front),
            "{drawn:?} against {front}"
        );
    }
}

#[wasm_bindgen_test]
fn fallback_construction_uses_the_native_rectangular_footprint() {
    let mut art = art_with_archers();
    art.compositions[0].footprint = [2.0, 4.0];
    let site = actor(SceneUnitKind::foundation(109), 1, [10.5; 2]);
    let frames = world_sprite_frames(&art, &[], &[], &[site], camera(), 0);
    assert_eq!(
        depths(&frames, 1),
        vec![super::super::scene_unit_depth(&art, site)]
    );
}

#[wasm_bindgen_test]
fn gate_fallback_depth_uses_its_oriented_footprint() {
    let art = art_with_archers();
    for facing in [0, 16] {
        let mut gate = actor(SceneUnitKind::PalisadeGate, 1, [10.5; 2]);
        gate.facing = facing;
        let near = if facing == 0 {
            [10.5, 11.3]
        } else {
            [11.3, 10.5]
        };
        let scout = actor(SceneUnitKind::ArcherStand, 11, near);
        let frames = world_sprite_frames(&art, &[], &[], &[gate, scout], camera(), 0);
        let gate = depths(&frames, 1);
        let scout = depths(&frames, 11);
        assert_eq!(gate.len(), 1);
        assert!((23.5..23.6).contains(&gate[0]));
        assert!(!scout.is_empty() && scout.iter().all(|depth| *depth > gate[0]));
    }
}

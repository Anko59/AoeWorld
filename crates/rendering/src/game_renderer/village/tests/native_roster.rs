use super::*;
fn sequence(art: &GameArt, count: usize) -> Vec<GameFrame> {
    (0..count)
        .map(|i| {
            let mut f = art.village[1][0];
            f.atlas.uv[0] = i as f32 / 4096.0;
            f
        })
        .collect()
}

#[wasm_bindgen_test]
fn imported_gate_is_visible_at_its_native_hotspot_before_residency() {
    let mut art = art();
    let mut frame = art.village[1][0];
    frame.size = [240.0, 80.0];
    frame.anchor = [200.0, 30.0];
    frame.stream = 7;
    art.actors = vec![vec![frame]];
    art.actor_rows = vec![1];
    let mut gate = unit(SceneUnitKind::imported_actor(0, false, true).unwrap());
    let camera = SceneCamera {
        viewport: [160.0, 120.0],
        ..camera()
    };
    gate.position = [2.5, -1.5];
    assert!(crate::scene_building_visible(&art, gate, camera, 0));
    gate.position = [4.5, -3.5];
    assert!(!crate::scene_building_visible(&art, gate, camera, 0));
}

#[wasm_bindgen_test]
fn navy_and_workers_preserve_every_native_direction_and_full_phase() {
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    for kind in [
        SceneUnitKind::Galley,
        SceneUnitKind::WarGalley,
        SceneUnitKind::FireShip,
        SceneUnitKind::DemolitionShip,
        SceneUnitKind::TransportShip,
        SceneUnitKind::VillagerWalk,
        SceneUnitKind::ChopperWork,
        SceneUnitKind::CarryWood,
    ] {
        let slot = kind.actor_slot().unwrap();
        art.actors[slot] = sequence(&art, 16 * 60);
        for row in 0..16 {
            for phase in [0, 31, 59] {
                let u = unit(kind).with_actor_frame(row | phase << 4);
                assert_eq!(frames(&art, u).unwrap().1, 60);
                let draw = world_sprite_frames(&art, &[], &[], &[u], camera(), 0);
                assert_eq!(
                    draw.last().unwrap().1.atlas,
                    art.actors[slot][usize::from(row) * 60 + usize::from(phase)].atlas
                );
                assert!(
                    draw.last().unwrap().0.uv[2] > 0.0,
                    "native directions are never mirrored"
                );
            }
        }
    }
}
#[wasm_bindgen_test]
fn native_fishing_poses_keep_sail_and_fisher_animation_rows() {
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    for (kind, stride) in [
        (SceneUnitKind::FishingShipWorking, 30),
        (SceneUnitKind::VillagerFishing, 60),
    ] {
        let slot = kind.actor_slot().unwrap();
        art.actors[slot] = sequence(&art, 16 * stride);
        let u = unit(kind).with_actor_frame(15 | ((stride - 1) as u16) << 4);
        assert_eq!(frames(&art, u).unwrap().1, stride);
        let draw = world_sprite_frames(&art, &[], &[], &[u], camera(), 0);
        assert_eq!(
            draw.last().unwrap().1.atlas,
            art.actors[slot][16 * stride - 1].atlas
        );
    }
}
#[wasm_bindgen_test]
fn worker_picking_uses_the_unmirrored_native_hotspot_for_all_sixteen_headings() {
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    let kind = SceneUnitKind::HunterStand;
    let mut frame = art.village[1][0];
    frame.size = [12.0, 18.0];
    frame.anchor = [2.0, 16.0];
    art.actors[kind.actor_slot().unwrap()] = vec![frame; 16];
    let mut camera = camera();
    camera.center = [0.0; 2];
    for row in 0..16 {
        let mut u = unit(kind).with_actor_frame(row);
        u.position = [0.0; 2];
        let bounds = super::super::scene_unit_bounds(&art, u, camera, 0).unwrap();
        assert!((bounds[0] - (camera.viewport[0] / 2.0 - 2.0 * 4.0 / 3.0)).abs() < 0.001);
    }
}
#[wasm_bindgen_test]
fn work_and_carry_cells_use_their_own_pose_and_missing_art_draws_a_marker() {
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    for (kind, phase) in [
        (SceneUnitKind::ChopperWork, 7),
        (SceneUnitKind::CarryWood, 0),
    ] {
        let slot = kind.actor_slot().unwrap();
        art.actors[slot] = sequence(&art, 16 * 15);
        let u = unit(kind).with_actor_frame(phase << 4);
        let draw = world_sprite_frames(&art, &[], &[], &[u], camera(), 7);
        assert_eq!(
            draw.last().unwrap().1.atlas,
            art.actors[slot][usize::from(phase)].atlas
        );
    }
    art.actors.clear();
    let draw = world_sprite_frames(
        &art,
        &[],
        &[],
        &[unit(SceneUnitKind::Villager)],
        camera(),
        7,
    );
    assert_eq!(draw.len(), 1);
    assert_eq!(draw[0].0.color, [0.25, 0.57, 0.96, 1.0]);
}

#[wasm_bindgen_test]
fn single_direction_ship_deaths_use_their_dat_row_for_every_native_heading() {
    let mut art = art();
    art.actors = vec![Vec::new(); 167];
    art.actor_rows = vec![16; 167];
    let kind = SceneUnitKind::GalleyDie;
    let slot = kind.actor_slot().unwrap();
    art.actor_rows[slot] = 1;
    art.actors[slot] = sequence(&art, 10);
    for heading in 0..16 {
        let u = unit(kind).with_actor_frame(heading | 9 << 4);
        let draw = world_sprite_frames(&art, &[], &[], &[u], camera(), 0);
        assert_eq!(draw.last().unwrap().1.atlas, art.actors[slot][9].atlas);
        assert!(super::super::scene_unit_bounds(&art, u, camera(), 0).is_some());
    }
}

#[wasm_bindgen_test]
fn rebased_stone_barriers_keep_dat_identity_and_do_not_alias_native_actors() {
    assert_eq!(std::mem::size_of::<SceneUnitKind>(), 2);
    assert_eq!(std::mem::size_of::<SceneUnit>(), 32);
    for (slot, id) in [(71, 117), (72, 490), (73, 490)] {
        let kind = SceneUnitKind::building(slot);
        assert_eq!(kind.building_id(), Some(id));
        assert_eq!(kind.building_slot(), Some(slot));
        assert_eq!(kind.actor_slot(), None);
    }
    for slot in 0..167_u16 {
        assert!(SceneUnitKind::actor(slot).actor_slot().is_some());
        assert_eq!(SceneUnitKind::actor(slot).building_slot(), None);
    }
}

#[wasm_bindgen_test]
fn rebased_stone_gate_uses_the_dat_open_state() {
    let mut art = art();
    let building = &mut art.compositions[0];
    building.unit_id = 490;
    let closed = building.parts[0].clone();
    let mut open = closed.clone();
    open.frame.atlas.uv[0] += 0.25;
    let expected = open.frame.atlas;
    building.parts = vec![closed];
    building.states = vec![(5, vec![open])];
    let draw = world_sprite_frames(
        &art,
        &[],
        &[],
        &[unit(SceneUnitKind::OpenStoneGate)],
        camera(),
        0,
    );
    assert_eq!(draw.last().unwrap().1.atlas, expected);
}

#[wasm_bindgen_test]
fn current_building_slots_round_trip_without_claiming_actor_tags() {
    for slot in 0..=87 {
        let kind = SceneUnitKind::building(slot);
        if slot == 22 {
            assert!(kind.actor_slot().is_some());
            assert_eq!(kind.building_slot(), None);
        } else {
            assert_eq!(kind.building_slot(), Some(slot));
            assert_eq!(kind.actor_slot(), None);
        }
    }
}

#[wasm_bindgen_test]
fn imperial_actor_tags_round_trip_all_current_poses_in_a_compact_scene() {
    assert_eq!(std::mem::size_of::<SceneUnit>(), 32);
    for slot in 167..217_u8 {
        let kind = SceneUnitKind::actor(u16::from(slot));
        assert_eq!(kind.actor_slot(), Some(usize::from(slot)));
        assert_eq!(kind.building_slot(), None);
    }
}
#[wasm_bindgen_test]
fn gunpowder_cavalry_and_siege_actor_tags_exceed_one_byte_slots() {
    // The land units and their new native effects follow the 63 naval poses.
    for slot in 287..350 {
        let kind = SceneUnitKind::actor(slot);
        // Identical animations share a canonical slot inside the new range.
        assert!(kind.actor_slot().is_some_and(|canonical| canonical >= 287));
        assert_eq!(kind.building_slot(), None);
    }
}
#[wasm_bindgen_test]
fn galley_bolt_uses_the_five_projectile_rows_and_mirrors_eastward_flights() {
    // Packed facings run south, then south-west to north-west, then back via
    // the mirrored east side, exactly like the arrow.
    for (facing, row, mirrored) in [
        (0, 0, false),
        (1, 1, true),
        (2, 2, true),
        (3, 3, true),
        (4, 4, false),
        (5, 3, false),
        (6, 2, false),
        (7, 1, false),
    ] {
        let u = unit(SceneUnitKind::Bolt).with_actor_frame(facing);
        assert_eq!(unit_direction(u, 5), (row, mirrored), "facing {facing}");
    }
}

#[wasm_bindgen_test]
fn pose_indices_above_255_are_not_truncated_to_a_byte() {
    // An index of 256 + n once wrapped to n; it must stay distinct (it falls
    // back to the scout tag while the table is shorter than 256 poses).
    for n in [0_u16, 5, 100] {
        assert_ne!(SceneUnitKind::actor(256 + n), SceneUnitKind::actor(n));
    }
}

#[wasm_bindgen_test]
fn relic_and_carrier_poses_have_distinct_native_render_slots() {
    for (slot, kind) in [
        (366, SceneUnitKind::RelicStand),
        (367, SceneUnitKind::MonkWithRelicStand),
        (368, SceneUnitKind::MonkWithRelicWalk),
    ] {
        assert_ne!(kind, SceneUnitKind::MonkStand);
        assert_eq!(SceneUnitKind::actor(slot), kind);
        assert_eq!(kind.actor_slot(), Some(usize::from(slot)));
    }
}

#[wasm_bindgen_test]
fn imported_actor_uses_the_ninth_facing_and_mirrors_the_opposite_heading() {
    let mut art = art();
    let slot = 600;
    art.actors.resize(slot + 1, Vec::new());
    art.actor_rows.resize(slot + 1, 1);
    art.actor_rows[slot] = 9;
    art.actors[slot] = sequence(&art, 9 * 3);
    let kind = SceneUnitKind::imported_actor(slot as u16, false, false).unwrap();
    let east = unit(kind).with_actor_frame(1 | (2 << 4));
    let west = unit(kind).with_actor_frame(15 | (2 << 4));
    let a = world_sprite_frames(&art, &[], &[], &[east], camera(), 0);
    let b = world_sprite_frames(&art, &[], &[], &[west], camera(), 0);
    assert_eq!(a.last().unwrap().1.atlas, b.last().unwrap().1.atlas);
    assert!(a.last().unwrap().0.uv[2] > 0.0);
    assert!(b.last().unwrap().0.uv[2] < 0.0);
    let back = unit(kind).with_actor_frame(8 | (2 << 4));
    let draw = world_sprite_frames(&art, &[], &[], &[back], camera(), 0);
    assert_eq!(draw.last().unwrap().1.atlas, art.actors[slot][26].atlas);
}

#[wasm_bindgen_test]
fn imported_building_hit_follows_the_displayed_native_cell() {
    let mut art = art();
    let slot = 600;
    art.actors.resize(slot + 1, Vec::new());
    art.actor_rows.resize(slot + 1, 1);
    art.actors[slot] = vec![
        GameFrame {
            stream: 1,
            atlas: crate::AtlasAddress::WHITE,
            size: [96.0, 100.0],
            anchor: [48.0, 96.0],
        },
        GameFrame {
            stream: 2,
            atlas: crate::AtlasAddress::WHITE,
            size: [30.0, 20.0],
            anchor: [15.0, 20.0],
        },
    ];
    art.resident = vec![None; 2];
    let building = SceneUnitKind::imported_actor(slot as u16, false, true).unwrap();
    let overlay = SceneUnitKind::imported_actor(slot as u16, false, false).unwrap();
    let scene = [unit(building).with_actor_frame(1 << 4)];
    let hit = |art: &GameArt, kind, x, y| {
        let unit = unit(kind).with_actor_frame(1 << 4);
        crate::game_renderer::drawn(art, unit, camera(), 0)
            .parts(0)
            .iter()
            .any(|part| part.building_hit(unit, aoe_core::ScreenPoint { x, y }))
    };
    assert_eq!(crate::scene_native_frames(&art, &scene, camera(), 0), [2]);
    assert_eq!(
        crate::scene_native_prefetch(&art, &scene, camera(), 0),
        (vec![], vec![1, 2])
    );
    assert_eq!(
        crate::scene_native_substitutes(&art, &scene, &[], camera(), 0),
        [(2, 0, true)]
    );
    assert!(!hit(&art, building, 400.0, 290.0), "no drawable cell");
    art.resident[0] = Some(crate::AtlasAddress::WHITE);
    assert!(hit(&art, building, 430.0, 230.0), "resident roof");
    assert!(!hit(&art, building, 500.0, 230.0), "outside sprite");
    assert!(!hit(&art, overlay, 430.0, 230.0), "damage overlay");
    art.resident[1] = Some(crate::AtlasAddress::WHITE);
    assert!(!hit(&art, building, 430.0, 230.0), "smaller next cell");
    assert!(hit(&art, building, 400.0, 290.0));
}

#[wasm_bindgen_test]
fn shelter_flag_anchor_matches_the_top_of_the_emitted_building() {
    let art = art();
    let camera = camera();
    let shelter = unit(SceneUnitKind::BuildingTownCenter);
    let drawn = world_sprite_frames(&art, &[], &[], &[shelter], camera, 0);
    let top = drawn
        .into_iter()
        .map(|(sprite, _, _, _)| {
            (1.0 - f64::from(sprite.position[1] + sprite.radius[1])) * camera.viewport[1] / 2.0
        })
        .reduce(f64::min);
    assert!(top.is_some());
    assert_eq!(crate::scene_building_top(&art, shelter, camera, 0), top);
}

#[wasm_bindgen_test]
fn a_quarter_pixel_roof_lift_does_not_use_the_effect_path() {
    let visual = crate::SceneUnitVisual::new(false);
    let flag = visual.with_roof_lift(0.25);
    assert_eq!(flag.roof_lift(), Some(0.25));
    assert!(!flag.effect());
    assert!(visual.with_effect().effect());
}

#[wasm_bindgen_test]
fn native_garrison_flags_stand_on_the_roof_and_share_the_building_depth() {
    let mut art = art();
    let frame = art.village[1][0];
    let building_frame = GameFrame {
        size: [220.0, 159.0],
        anchor: [110.0, 101.0],
        ..frame
    };
    let flag_frame = |anchor| GameFrame {
        size: [24.0, 26.0],
        anchor: [10.0, anchor],
        ..frame
    };
    art.actors = vec![
        vec![building_frame],
        vec![flag_frame(0.0)],
        vec![flag_frame(136.0)],
        vec![flag_frame(95.0)],
    ];
    art.actor_rows = vec![1; 4];
    let actor = |slot| unit(SceneUnitKind::imported_actor(slot, false, true).unwrap());
    let mut building = actor(0);
    building.visual = building.visual.with_building_size([4, 4]);
    let camera = camera();
    let roof = crate::scene_building_top(&art, building, camera, 0).unwrap();
    for (slot, needs_lift) in [(1, true), (2, false), (3, false)] {
        let mut flag = actor(slot);
        flag.visual = flag.visual.with_selected(true);
        let flag_top = crate::scene_building_top(&art, flag, camera, 0).unwrap();
        let flag = crate::scene_roof_flag(&art, building, flag);
        assert!(!flag.visual.selected());
        assert!(!flag.visual.construction_foundation());
        let after = crate::scene_unit_bounds(&art, flag, camera, 0).unwrap();
        if needs_lift {
            assert!(after[3] <= roof + 1.0, "flag pole is below the roof");
        }
        assert_eq!(after[1] < flag_top, needs_lift);
        let (ground, standing): (Vec<_>, Vec<_>) =
            world_sprite_frames(&art, &[], &[], &[building, flag], camera, 0)
                .into_iter()
                .filter(|&(_, _, _, id)| id == u64::from(building.id.0))
                .partition(|(sprite, _, _, _)| sprite.pages[3] & Sprite::GROUND != 0);
        assert_eq!(ground.len(), 1, "only the building casts a shadow");
        assert_eq!(standing.len(), 2, "building and flag both draw");
        assert_eq!(standing[0].2, standing[1].2, "flag shares the roof depth");
        assert_ne!(standing[0].0.pages[3] & Sprite::OCCLUDER, 0);
        assert_eq!(standing[1].0.pages[3] & Sprite::OCCLUDER, 0);
    }
}

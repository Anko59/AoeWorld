use super::tests::{art, camera, unit};
use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn town_center_site_preserves_sloping_ground() {
    let art = art();
    let site = SceneUnit {
        position: [0.0; 2],
        visual: crate::SceneUnitVisual::new(false).with_building_size([2, 4]),
        ..unit(SceneUnitKind::foundation(109))
    };
    let mut terrain = (-4..4)
        .flat_map(|y| {
            (-4..4).map(move |x| {
                let mut surface = SceneTerrainSurface::flat(f64::from(y));
                surface.corner_game_height_levels = [y, y, y + 1, y + 1];
                SceneTerrain {
                    position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                    material: 0,
                    elevation_meters: f64::from(y) + 0.5,
                    surface,
                    appearance: None,
                }
            })
        })
        .collect::<Vec<_>>();
    let before = terrain.clone();
    crate::apply_building_foundations(&mut terrain, &art, &[site]);
    for (tile, source) in terrain.iter().zip(&before) {
        assert_eq!(tile.material, source.material);
        assert_eq!(tile.appearance, source.appearance);
        assert_eq!(tile.surface, source.surface);
        assert_eq!(tile.elevation_meters, source.elevation_meters);
    }
}

#[wasm_bindgen_test]
fn native_construction_clears_the_uphill_ground_without_moving_its_art_anchor() {
    let mut art = art();
    let slot = art.actors.len();
    art.actors.push(vec![art.compositions[0].parts[0].frame]);
    art.actor_rows.resize(slot + 1, 1);
    let building = SceneUnit {
        visual: crate::SceneUnitVisual::new(false)
            .with_building_size([4, 4])
            .with_construction_foundation(),
        ..unit(SceneUnitKind::imported_actor(slot as u16, false, true).unwrap())
    };
    let uphill = SceneTerrain {
        position: [1.5, 1.5],
        material: 2,
        elevation_meters: 1.5,
        surface: SceneTerrainSurface {
            corner_game_height_levels: [1, 1, 2, 2],
            kind: SceneTerrainSurface::RAMP,
            ..SceneTerrainSurface::flat(0.0)
        },
        appearance: None,
    };
    let draw = |terrain: &[SceneTerrain]| {
        *super::super::world_sprite_frames(&art, terrain, &[], &[building], camera(), 0)
            .last()
            .unwrap()
    };
    let (flat, _, flat_depth, _) = draw(&[]);
    let (slope, _, slope_depth, _) = draw(&[uphill]);
    assert_eq!(flat.position, slope.position);
    assert!(flat_depth < 8.0 && slope_depth > 8.0);
    // Shared chunk patches lift the site like one flat list, wherever it stands.
    let far = SceneTerrain {
        position: [90.5, 90.5],
        ..uphill
    };
    let patches = [far, uphill].map(|tile| std::rc::Rc::new(crate::GroundPatch::new(vec![tile])));
    let depths = crate::game_renderer::ground::contacts::depths;
    let shared = depths(&[building], crate::SceneGround::Patches(&patches));
    assert_eq!(shared, depths(&[building], (&[far, uphill][..]).into()));
    assert!(shared.raise(building.id, 0.0) > 0.0);
}

#[wasm_bindgen_test]
fn explored_buildings_keep_natural_and_crop_materials_before_fog_shading() {
    let mut art = art();
    art.compositions.push(crate::BuildingArt {
        unit_id: 50,
        footprint: [3.0; 2],
        foundation_material: Some(17),
        parts: Vec::new(),
        states: Vec::new(),
        construction: Vec::new(),
        damage: Vec::new(),
    });
    for (kind, expected) in [(SceneUnitKind::TownCenter, 0), (SceneUnitKind::Farm, 17)] {
        let mut terrain = vec![SceneTerrain {
            position: [0.5; 2],
            material: 0,
            elevation_meters: 0.0,
            surface: SceneTerrainSurface::flat(0.0),
            appearance: None,
        }];
        crate::apply_building_foundations(&mut terrain, &art, &[unit(kind)]);
        assert_eq!(terrain[0].material, expected);
        for triangle in crate::projected_surface_triangles(&terrain, camera()) {
            let vertices = super::super::fog::vertices(&triangle, &|_| 0.45);
            assert_eq!(vertices, [0.45; 3]);
            // The fog flag occupies the high byte, preserving material/page data.
            let (mut packet, _) = super::super::filter_fixture::sprite();
            packet.pages = [1, 2, 0x0011_0200, 7];
            let before = packet.pages;
            super::super::fog::surface_packet(&mut packet, vertices);
            assert_eq!(packet.pages[2] & 0x00ff_ffff, before[2]);
            assert_ne!(packet.pages[2] >> 24, 0);
            assert_eq!(
                [packet.pages[0], packet.pages[1], packet.pages[3]],
                [1, 2, 7]
            );
        }
    }
}

#[wasm_bindgen_test]
fn dock_foundations_extend_one_tile_and_retain_the_landscape_mixer() {
    let art = art();
    for kind in [SceneUnitKind::Dock, SceneUnitKind::foundation(45)] {
        let mut terrain = (-4..=4)
            .flat_map(|y| {
                (-4..=4).map(move |x| SceneTerrain {
                    position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                    material: 0,
                    elevation_meters: 0.0,
                    surface: SceneTerrainSurface::flat(0.0),
                    appearance: Some(crate::SceneTerrainAppearance {
                        road: 0,
                        canopy_strength: 700,
                        floor_strength: 800,
                        palette: 2,
                        exposure: 30,
                        height_band: 1,
                    }),
                })
            })
            .collect::<Vec<_>>();
        let dock = SceneUnit {
            visual: crate::SceneUnitVisual::new(false).with_building_size([4, 4]),
            ..unit(kind)
        };
        crate::apply_building_foundations(&mut terrain, &art, &[dock]);
        assert_eq!(terrain.iter().filter(|t| t.material == 2).count(), 36);
        for tile in terrain.iter().filter(|t| t.material == 2) {
            let appearance = tile
                .appearance
                .expect("foundation participates in ground mixing");
            assert_eq!(appearance.floor_strength, 0, "no forest litter over dirt");
            assert_eq!(appearance.canopy_strength, 0);
        }
        let faces = crate::projected_surface_triangles(&terrain, camera());
        assert!(
            faces.iter().any(|f| f.mix != [0; 6]),
            "map foundations must use noisy ground shares, not metadata-free vertex splats"
        );
    }
}

#[wasm_bindgen_test]
fn ordinary_buildings_keep_the_ground_even_with_an_imported_foundation() {
    let mut art = art();
    art.compositions[0].foundation_material = Some(2);
    art.compositions[0].footprint = [4.0, 4.0];
    let terrain = (-4..5)
        .flat_map(|y| {
            (-4..5).map(move |x| SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: 0,
                elevation_meters: 0.0,
                surface: SceneTerrainSurface::flat(0.0),
                appearance: None,
            })
        })
        .collect::<Vec<_>>();
    for kind in [SceneUnitKind::TownCenter, SceneUnitKind::foundation(109)] {
        let mut after = terrain.clone();
        crate::apply_building_foundations(&mut after, &art, &[unit(kind)]);
        for (actual, original) in after.iter().zip(&terrain) {
            assert_eq!(actual.position, original.position);
            assert_eq!(actual.material, original.material);
            assert_eq!(actual.surface, original.surface);
            assert_eq!(actual.appearance, original.appearance);
        }
        for face in crate::projected_surface_triangles(&after, camera()) {
            assert!(!face.texture_materials.is_some_and(|m| m.contains(&2)));
        }
    }
    art.compositions[0].foundation_material = None;
    let mut after = terrain.clone();
    crate::apply_building_foundations(&mut after, &art, &[unit(SceneUnitKind::TownCenter)]);
    assert!(after.iter().all(|t| t.material == 0));
}

#[wasm_bindgen_test]
fn farm_crops_stay_in_the_footprint_and_neighbouring_margins_do_not_erase_them() {
    let mut art = art();
    art.compositions.push(crate::BuildingArt {
        unit_id: 50,
        footprint: [3.0; 2],
        foundation_material: Some(17),
        parts: Vec::new(),
        states: Vec::new(),
        construction: Vec::new(),
        damage: Vec::new(),
    });
    let farm = unit(SceneUnitKind::Farm);
    let mut house = unit(SceneUnitKind::House);
    house.position = [3.0, 0.5];
    for units in [vec![farm, house], vec![house, farm]] {
        let mut tiles = [-1.5, 1.5, 2.5].map(|x| SceneTerrain {
            position: [x, 0.5],
            material: 0,
            elevation_meters: 0.0,
            surface: SceneTerrainSurface::flat(0.0),
            appearance: None,
        });
        crate::apply_building_foundations(&mut tiles, &art, &units);
        assert_eq!(tiles.map(|t| t.material), [2, 17, 2]);
    }
}

#[wasm_bindgen_test]
fn only_farms_replace_land_among_starting_buildings_without_trial_art() {
    let mut art = art();
    art.compositions.clear();
    for slot in 0..9 {
        let kind = SceneUnitKind::building(slot);
        let side = kind.building_side().unwrap();
        for kind in [
            kind,
            SceneUnitKind::foundation(kind.building_id().unwrap() as i16),
        ] {
            let mut terrain = vec![
                SceneTerrain {
                    position: [0.5; 2],
                    material: 0,
                    elevation_meters: 0.0,
                    surface: SceneTerrainSurface::flat(0.0),
                    appearance: None,
                },
                SceneTerrain {
                    position: [side + 1.0; 2],
                    material: 0,
                    elevation_meters: 0.0,
                    surface: SceneTerrainSurface::flat(0.0),
                    appearance: None,
                },
            ];
            crate::apply_building_foundations(&mut terrain, &art, &[unit(kind)]);
            assert_eq!(
                terrain[0].material,
                if slot == 5 { 2 } else { 0 },
                "{kind:?}"
            );
            assert_eq!(terrain[1].material, 0, "outside {kind:?}");
        }
    }
}

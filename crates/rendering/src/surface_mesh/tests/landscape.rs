use super::appearance_tests::camera;
use super::*;

#[wasm_bindgen_test]
fn landscape_metadata_has_neutral_legacy_packets_and_bounded_order_stable_lod() {
    let appearance = crate::SceneTerrainAppearance {
        road: 0,
        floor_strength: 650,
        canopy_strength: 650,
        palette: 1,
        exposure: 2,
        height_band: 3,
    };
    assert_eq!(landscape::pack(None), 0);
    assert_eq!(
        landscape::pack(Some(crate::SceneTerrainAppearance {
            road: 0,
            floor_strength: 0,
            canopy_strength: 0,
            palette: 0,
            exposure: 0,
            height_band: 0,
        })),
        1
    );
    let word = landscape::pack(Some(appearance));
    assert_eq!(word & 1, 1);
    assert_eq!((word >> 4) & 1023, 650);
    assert_eq!((word >> 14) & 1023, 650);
    assert_eq!((word >> 24) & 3, 2);
    assert_eq!((word >> 26) & 7, 3);
    assert_eq!(word >> 29, 0);
    let mut terrain = (0..128)
        .flat_map(|y| {
            (0..128).map(move |x| SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: 0,
                elevation_meters: 0.0,
                surface: SceneTerrainSurface::flat(0.0),
                appearance: Some(crate::SceneTerrainAppearance {
                    floor_strength: if x % 7 == 0 { 1000 } else { 0 },
                    canopy_strength: if x % 7 == 0 { 1000 } else { 0 },
                    ..appearance
                }),
            })
        })
        .collect::<Vec<_>>();
    let view = camera([64.0; 2], 0.1, [4096.0, 2160.0]);
    let first = projected_surface_triangles(&terrain, view);
    assert!(first.len() <= MAX_SURFACE_TRIANGLES);
    terrain.reverse();
    let reverse = projected_surface_triangles(&terrain, view);
    assert_eq!(
        first
            .iter()
            .map(|t| (t.tile, t.appearance))
            .collect::<Vec<_>>(),
        reverse
            .iter()
            .map(|t| (t.tile, t.appearance))
            .collect::<Vec<_>>()
    );
    for sample in &mut terrain {
        sample.appearance = None;
    }
    let legacy = projected_surface_triangles(&terrain, view);
    assert_eq!(first.len(), legacy.len());
    for (new, old) in first.iter().zip(legacy) {
        assert_eq!(new.points.map(|p| p.world), old.points.map(|p| p.world));
        assert_eq!(new.pickable(), old.pickable());
        assert_eq!(old.appearance, 0);
    }
}

#[wasm_bindgen_test]
fn landscape_dirt_primary_survives_every_palette_and_floor_strength() {
    let frame = |page, x| GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page,
            uv: [x, 0.0, 0.01, 0.01],
        },
        size: [97.0, 49.0],
        anchor: [48.0, 24.0],
    };
    let mut art = test_art(frame(0, 0.0));
    art.terrain[1] = vec![frame(0, 0.1)];
    art.terrain[2] = vec![frame(1, 0.2)];
    art.terrain[6] = vec![frame(1, 0.3)];
    for palette in 0..6 {
        for floor_strength in [0, 650, 1000] {
            for material in [0, 1, 2, 6] {
                let metadata = crate::SceneTerrainAppearance {
                    road: 0,
                    floor_strength,
                    canopy_strength: 650,
                    palette,
                    exposure: 1,
                    height_band: 2,
                };
                let sample = SceneTerrain {
                    position: [0.5; 2],
                    material,
                    elevation_meters: 0.0,
                    surface: SceneTerrainSurface::flat(0.0),
                    appearance: Some(metadata),
                };
                let mut triangles =
                    projected_surface_triangles(&[sample], camera([0.5; 2], 1.0, [256.0, 128.0]));
                apply_terrain_textures(&mut triangles, &art);
                let primary = if material == 2 {
                    2
                } else if material == 1 || matches!(palette, 3 | 4) {
                    1
                } else {
                    0
                };
                assert!(!triangles.is_empty());
                for triangle in triangles {
                    let address = art.terrain[primary][0].atlas;
                    assert_eq!(
                        triangle.texture_materials,
                        Some([primary as u8, 6, primary as u8])
                    );
                    assert_eq!(triangle.texture_uv, Some(address));
                    let bed = art.terrain[6][0].atlas;
                    assert_eq!(
                        triangle.texture_blend,
                        (address != bed).then_some([bed, address])
                    );
                    assert_eq!(triangle.appearance, landscape::pack(Some(metadata)));
                    let packet = crate::web::surface_instance(&triangle, [256.0, 128.0], 0.0);
                    assert_eq!(
                        packet.pages[..3],
                        if address != bed {
                            [address.page, 1, address.page]
                        } else {
                            [address.page, 0, 0]
                        }
                    );
                    assert_eq!(
                        packet.pages[3],
                        triangle.appearance
                            | if address != bed {
                                landscape::INTERPOLATED_FLOOR
                            } else {
                                0
                            }
                    );
                }
            }
        }
    }
}

#[wasm_bindgen_test]
fn landscape_floor_restores_native_soil_and_preserves_metadata_free_and_absent_art() {
    let frame = |page| GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page,
            uv: [0.0, 0.0, 0.01, 0.01],
        },
        size: [97.0, 49.0],
        anchor: [48.0, 24.0],
    };
    let mut art = test_art(frame(0));
    art.terrain[6] = vec![frame(2)];
    art.terrain[2] = vec![frame(1)];
    let sample = SceneTerrain {
        position: [0.5; 2],
        material: 6,
        elevation_meters: 0.0,
        surface: SceneTerrainSurface::flat(0.0),
        appearance: Some(crate::SceneTerrainAppearance {
            road: 0,
            floor_strength: 650,
            canopy_strength: 650,
            palette: 0,
            exposure: 0,
            height_band: 0,
        }),
    };
    let mut triangles =
        projected_surface_triangles(&[sample], camera([0.5; 2], 1.0, [256.0, 128.0]));
    apply_terrain_textures(&mut triangles, &art);
    assert!(
        triangles
            .iter()
            .all(|t| t.texture_uv == Some(frame(0).atlas)
                && t.texture_blend == Some([frame(2).atlas, frame(0).atlas]))
    );
    let mut legacy = projected_surface_triangles(
        &[SceneTerrain {
            appearance: None,
            ..sample
        }],
        camera([0.5; 2], 1.0, [256.0, 128.0]),
    );
    apply_terrain_textures(&mut legacy, &art);
    assert!(legacy.iter().all(|t| t.texture_uv == Some(frame(2).atlas)
        && t.texture_blend.is_none()
        && t.appearance == 0));
    for native_present in [true, false] {
        for dirt_present in [true, false] {
            art.terrain[6] = native_present.then(|| frame(2)).into_iter().collect();
            art.terrain[2] = dirt_present.then(|| frame(1)).into_iter().collect();
            for material in [0, 2, 6] {
                let mut missing = projected_surface_triangles(
                    &[SceneTerrain { material, ..sample }],
                    camera([0.5; 2], 1.0, [256.0, 128.0]),
                );
                apply_terrain_textures(&mut missing, &art);
                let primary = if material == 2 && dirt_present {
                    frame(1)
                } else {
                    frame(0)
                };
                let bed = if native_present {
                    frame(2)
                } else if dirt_present {
                    frame(1)
                } else {
                    frame(0)
                };
                assert!(!missing.is_empty());
                for t in missing {
                    assert_eq!(t.texture_uv, Some(primary.atlas));
                    assert_eq!(
                        t.texture_blend,
                        (primary.atlas != bed.atlas).then_some([bed.atlas, primary.atlas])
                    );
                    assert_eq!(
                        t.texture_materials,
                        Some([
                            if material == 2 { 2 } else { 0 },
                            if native_present { 6 } else { 2 },
                            if material == 2 { 2 } else { 0 }
                        ])
                    );
                }
            }
        }
    }
    for material in [4, 5, 7, 8, 9, 10] {
        let mut raw = projected_surface_triangles(
            &[SceneTerrain { material, ..sample }],
            camera([0.5; 2], 1.0, [256.0, 128.0]),
        );
        apply_terrain_textures(&mut raw, &art);
        assert!(raw.iter().all(|t| t.texture_blend.is_none()));
        assert!(
            raw.iter()
                .all(|t| t.appearance == landscape::pack(sample.appearance))
        );
        assert!(
            raw.iter()
                .all(|t| crate::web::surface_instance(t, [256.0, 128.0], 0.0).pages[3] == 0)
        );
    }
}

#[wasm_bindgen_test]
fn natural_ground_is_continuous_across_world_tiles_and_period_boundaries() {
    use landscape::margin;
    let mut range = [1.0_f32, 0.0_f32];
    for x in [-65, -1, 0, 31, 32, 524287] {
        for step in 0..=64 {
            let v = step as f32 / 64.0;
            let ripple = margin([x, -17], [1.0, v]);
            assert!((ripple - margin([x + 1, -17], [0.0, v])).abs() < 0.0001);
            assert!((margin([-17, x], [v, 1.0]) - margin([-17, x + 1], [v, 0.0])).abs() < 0.0001);
            range = [range[0].min(ripple), range[1].max(ripple)];
            assert!((-0.5..=0.5).contains(&ripple));
        }
    }
    assert!(range[1] - range[0] > 0.5);
}

#[wasm_bindgen_test]
fn natural_ground_farm_edges_respect_adjoining_furrows_and_chunk_halo() {
    use aoe_core::TileRect;
    let mut tiles = mix::fixture::terrain(0);
    for tile in &mut tiles {
        let [x, y] = tile_key(tile.position);
        if (-2..=3).contains(&x) && (-1..=1).contains(&y) {
            tile.material = if x < 1 {
                FARM_FIELD
            } else {
                UNSEEDED_FARM_FIELD
            };
            tile.appearance = None;
        }
    }
    let mut art = mix::fixture::art();
    art.terrain_topology[0] = Some(crate::TerrainTopology::Dds {
        size: [256; 2],
        period: [8; 2],
        level: 0,
    });
    for _ in 0..2 {
        let mut count = 0;
        for x in [-4, 0] {
            let rect = TileRect::from_xywh(x, -2, 4, 4);
            let mut faces = chunk_surface_triangles(&tiles, rect, 1, true);
            apply_terrain_textures(&mut faces, &art);
            for f in faces
                .iter()
                .filter(|f| !f.skirt() && appearance::is_farm_field(f.material))
            {
                count += 1;
                let [x, y] = f.texture_tile;
                let expected = u32::from(x == -2)
                    | u32::from(x == 3) << 1
                    | u32::from(y == -1) << 2
                    | u32::from(y == 1) << 3;
                assert_eq!((f.appearance >> 4) & 15, expected);
                assert_eq!(f.texture_blend.is_some(), expected != 0);
                assert_eq!(f.texture_materials.unwrap()[0], f.material);
                if expected != 0 {
                    assert_eq!(landscape::soil(f.appearance, [0.5; 2], 0.5), 0.);
                    let p = if x == -2 {
                        [0., 0.5]
                    } else if x == 3 {
                        [1., 0.5]
                    } else {
                        [0.5, if y == -1 { 0. } else { 1. }]
                    };
                    assert_eq!(landscape::soil(f.appearance, p, -0.5), 1.);
                }
            }
        }
        assert_eq!(count, 36);
        tiles.reverse();
    }
}

#[wasm_bindgen_test]
fn natural_ground_canopy_uses_shared_litter_instead_of_cell_owner() {
    let a = 1;
    let b = 1 | (1000 << 4) | (1000 << 14);
    for ripple in [-0.5, 0.0, 0.5] {
        let draw = |word| {
            assert!(landscape::woodland(word));
            let (changed, share) = landscape::forest(word, 0.5, ripple);
            assert_eq!((changed >> 14) & 1023, (share * 1000.).round() as u32);
            landscape::texel(
                [[92, 155, 66, 255], [115, 90, 42, 255], [0; 4]],
                [1. - share, share, 0.],
                0,
                changed,
            )
        };
        assert_eq!(draw(a), draw(b));
        assert_eq!(landscape::forest(a, 0., ripple).1, 0.);
        assert_eq!(landscape::forest(b, 1., ripple).1, 1.);
    }
    assert_ne!(
        landscape::forest(b, 0.5, -0.5).1,
        landscape::forest(b, 0.5, 0.5).1
    );
    assert!(!landscape::woodland(1 | 500 << 14));
}

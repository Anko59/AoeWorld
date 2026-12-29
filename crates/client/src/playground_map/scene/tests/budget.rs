use super::*;
use aoe_rendering::projected_surface_triangles;

fn ridge(width: i32, height: i32, boundary: i32) -> Vec<SceneTerrain> {
    (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| {
                let level = if x < boundary { 8 } else { 0 };
                SceneTerrain {
                    position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                    material: 7,
                    appearance: None,
                    elevation_meters: f64::from(level),
                    surface: SceneTerrainSurface {
                        corner_game_height_levels: [level; 4],
                        triangulation: 0,
                        water: 0,
                        kind: if (boundary - 3..boundary).contains(&x) {
                            SceneTerrainSurface::CLIFF_LEDGE
                        } else {
                            SceneTerrainSurface::PLATEAU
                        },
                    },
                }
            })
        })
        .collect()
}

fn bounded(
    terrain: &[SceneTerrain],
    camera: SceneCamera,
    expected_capacity: usize,
) -> Vec<ProjectedSurfaceTriangle> {
    let mesh = projected_surface_triangles(terrain, camera);
    assert!(
        mesh.len() <= 24_576,
        "ground plus skirts exceed bound: {} triangles, capacity {}",
        mesh.len(),
        mesh.capacity()
    );
    assert_eq!(
        mesh.capacity(),
        expected_capacity,
        "the mesh retains the scene-sized triangle allocation"
    );
    assert!(!mesh.iter().all(|t| t.skirt()), "ground stays present");
    mesh
}

#[wasm_bindgen_test]
fn wide_and_tall_coarse_scenes_keep_all_skirt_triangles_in_budget() {
    for (width, height, boundary, viewport_width, focus, capacity) in [
        (128, 96, 63, 4096.0, 4.0, 6_620),
        (96, 128, 48, 3840.0, 2.0, 6_526),
    ] {
        let mesh = bounded(
            &ridge(width, height, boundary),
            SceneCamera {
                center: [f64::from(width) / 2.0, f64::from(height) / 2.0],
                zoom: 0.25,
                viewport: [viewport_width, 2160.0],
                focus_elevation_meters: focus,
            },
            capacity,
        );
        assert_eq!(
            mesh.iter().filter(|t| t.skirt()).count(),
            height as usize,
            "{width} by {height} ridge"
        );
        assert!(
            mesh.iter()
                .filter(|t| t.skirt())
                .any(|t| t.points.iter().any(|p| p.world[2] == 8.0)),
            "{width} by {height} ridge loses its upper edge"
        );
    }
}

#[wasm_bindgen_test]
fn review_f3_generated_mountain_rectangle_keeps_its_coarse_cliff_inside_budget() {
    let generator = fixture::plane(-432, 0);
    let terrain = fixture::region(&generator, 96..192, 576..704);
    let ledge = terrain
        .iter()
        .find(|s| s.position == [128.5, 600.5])
        .unwrap();
    assert_eq!(ledge.surface.kind, SceneTerrainSurface::CLIFF_LEDGE);
    assert_eq!(ledge.surface.corner_game_height_levels, [184; 4]);
    let eastern = terrain
        .iter()
        .find(|s| s.position == [130.5, 600.5])
        .unwrap();
    assert_eq!(eastern.surface.corner_game_height_levels[0], 183);
    let mesh = bounded(
        &terrain,
        SceneCamera {
            center: [144.0, 640.0],
            zoom: 0.25,
            viewport: [4096.0, 2160.0],
            focus_elevation_meters: 179.0,
        },
        7_248,
    );
    assert!(
        mesh.iter().any(|t| t.skirt()
            && t.tile == [128, 600]
            && t.points.iter().any(|p| p.world[2] == 184.0)),
        "generated ledge boundary must stay drawn"
    );
}

#[wasm_bindgen_test]
async fn an_old_subscription_rejection_keeps_the_current_view() {
    let mut client = super::client_with_backend(&super::contact_scene(), Some("canvas")).await;
    client.asked = 3;
    let active = Some(aoe_core::TileRect::from_xywh(0, 0, 4, 4));
    client.sent_region = active;
    crate::playground::game::subscription::refuse_over_limit(&mut client, 2);
    assert_eq!(client.sent_region, active);
    assert!(client.subscription_guard);

    crate::playground::game::subscription::refuse_over_limit(&mut client, 3);
    assert_eq!(client.sent_region, None);
    assert!(!client.subscription_guard);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn fog_free_close_view_waits_for_the_delivered_town_not_the_sent_request() {
    use crate::playground::game::subscription;
    let mut client = super::client_with_backend(&super::contact_scene(), Some("canvas")).await;
    client.config.width_tiles = 5000;
    client.config.height_tiles = 5000;
    client.camera.center = [2500.0; 2];
    client.camera.zoom = 0.62;
    client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: aoe_core::TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    let home = subscription::request_bounds(&client);
    client.asked_regions.insert(1, home);
    subscription::received(&mut client, 1);
    assert!(subscription::buildings_cover_view(&client));
    client.camera.center[0] += 150.0;
    let town = subscription::request_bounds(&client);
    client.sent_region = Some(town);
    client.sent_unit_zoom = true;
    client.asked_regions.insert(2, town);
    assert!(subscription::subscribed_to_view(&client));
    assert!(!subscription::buildings_cover_view(&client));
    subscription::received(&mut client, 2);
    assert!(subscription::buildings_cover_view(&client));
    client.camera.center[0] += 1.0;
    assert!(subscription::buildings_cover_view(&client));
    client.canvas.remove();
}

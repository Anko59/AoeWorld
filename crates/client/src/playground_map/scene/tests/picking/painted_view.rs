use super::*;
use crate::playground::game::capture::{self, ChunkCounts};

const GROUND: ChunkCounts = ChunkCounts {
    pending: 48,
    failed: 0,
};

fn draw(client: &mut Client) {
    let scene = prepare(client);
    let camera = SceneCamera {
        center: client.camera.center,
        zoom: client.camera.zoom,
        viewport: client.camera.viewport,
        focus_elevation_meters: client.camera.focus_elevation_meters,
    };
    client.rendered_frame.invalidate();
    let drawn = crate::playground::game::map::render_cache::render_if_changed(
        client,
        &scene,
        &[],
        &[],
        camera,
        0,
        false,
    );
    assert!(drawn.unwrap());
}

/// What the page says at the end of an animation frame that drew nothing.
fn after_skip(client: &mut Client, ground: ChunkCounts) -> bool {
    client.capture.current_view = false;
    published(client, ground)
}

fn published(client: &mut Client, ground: ChunkCounts) -> bool {
    capture::update(client, ground);
    client.canvas.get_attribute("data-view-painted").as_deref() == Some("true")
}

#[wasm_bindgen_test]
async fn a_skipped_frame_keeps_saying_painted_only_while_the_picture_is_the_view() {
    let mut client = fixture(1.0).await;
    client.sent_region = Some(TileRect::from_xywh(
        0,
        0,
        client.config.width_tiles,
        client.config.height_tiles,
    ));
    client.sent_unit_zoom = true;
    (client.asked, client.revision) = (1, 1);
    client.capture.snapshot_revision = Some(1);
    assert!(!after_skip(&mut client, GROUND), "nothing is drawn yet");

    draw(&mut client);
    assert!(published(&mut client, GROUND));
    for _ in 0..3 {
        assert!(
            after_skip(&mut client, GROUND),
            "the picture is still on screen"
        );
    }

    let arrived = ChunkCounts::default();
    assert!(
        !after_skip(&mut client, arrived),
        "ground that arrived is not in the picture"
    );
    draw(&mut client);
    assert!(published(&mut client, arrived));

    let center = client.camera.center;
    client.camera.center[0] += 1.0;
    assert!(!after_skip(&mut client, arrived), "the camera moved");
    client.camera.center = center;
    assert!(after_skip(&mut client, arrived));

    (client.asked, client.revision) = (2, 2);
    client.capture.snapshot_revision = Some(2);
    assert!(
        !after_skip(&mut client, arrived),
        "the new view's units are not in the picture"
    );
    draw(&mut client);
    assert!(published(&mut client, arrived));

    client.rendered_frame.clear();
    assert!(!after_skip(&mut client, arrived), "the picture was dropped");
    client.canvas.remove();
}

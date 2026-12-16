//! Pixel-accurate picking: transparent sprite corners must not intercept
//! clicks meant for whatever is behind them (or for the ground).
use super::*;
use aoe_rendering::AtlasAddress;

fn alpha_tile(width: u32, height: u32, opaque: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let mut tile = vec![0_u8; (width * height * 4) as usize];
    for row in 0..height {
        for col in 0..width {
            if opaque(col, row) {
                tile[((row * width + col) * 4 + 3) as usize] = 255;
            }
        }
    }
    tile
}

#[wasm_bindgen_test]
async fn transparent_building_corner_misses_and_opaque_centre_hits() {
    let mut client = fixture(1.0).await;
    // The Town Center body is a 200x160 frame at page 2, texel origin (0, 0);
    // only its centre block is opaque, like a roof over transparent sky.
    let frame = &mut client.art.compositions[0].parts[0].frame;
    frame.atlas = AtlasAddress {
        page: 2,
        uv: [0.0, 0.0, 200.0 / 2048.0, 160.0 / 2048.0],
    };
    let tile = alpha_tile(200, 160, |col, row| {
        (80..120).contains(&col) && (60..100).contains(&row)
    });
    client
        .art
        .pick_masks
        .note_tile([2, 0, 0, 200, 160], &tile, 200, [0, 0]);

    // Transparent corner with nothing behind it: the click reaches the ground.
    click(&mut client, [-80.0, -120.0]);
    assert_eq!(client.selected.building_id, None, "transparent corner");
    assert!(client.selected.units.is_empty(), "transparent corner");

    // Transparent corner over the scout behind the roof: the scout is hit.
    click(&mut client, [0.0, -130.0]);
    assert_eq!(client.selected.units, [EntityId(1)], "through the roof");
    assert_eq!(client.selected.building_id, None, "through the roof");

    // An opaque pixel of the same rectangle still selects the building.
    click(&mut client, [0.0, -80.0]);
    assert_eq!(
        client.selected.building_id,
        Some(EntityId(8)),
        "opaque centre"
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn transparent_tree_corner_misses_and_opaque_trunk_hits() {
    let mut client = fixture(1.0).await;
    client.units.clear();
    client.village.buildings.clear();
    // The wood group is one 40x80 frame at page 2, texel origin (200, 0);
    // only the trunk strip is opaque.
    let mut frame = client.art.resources[0][0];
    frame.atlas = AtlasAddress {
        page: 2,
        uv: [200.0 / 2048.0, 0.0, 40.0 / 2048.0, 80.0 / 2048.0],
    };
    client.art.resources[1] = vec![frame];
    let tile = alpha_tile(40, 80, |col, row| {
        (10..30).contains(&col) && (30..60).contains(&row)
    });
    client
        .art
        .pick_masks
        .note_tile([2, 200, 0, 40, 80], &tile, 40, [0, 0]);
    let tree = aoe_map::ResourceNode::starting(TileCoord::new(98, 98), aoe_map::ResourceKind::Wood)
        .unwrap();
    client.resources.apply(aoe_protocol::ResourceState {
        snapshot_page: None,
        subscription_revision: 1,
        from_revision: None,
        revision: 0,
        changes: vec![aoe_protocol::ResourceAmount {
            id: tree.id,
            remaining: tree.initial_amount,
        }],
    });
    client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: aoe_core::Tick(0),
        region: TileRect::from_xywh(0, 0, 1, 1),
        tiles: vec![],
        overview: vec![],
        disabled: true,
    });
    // Inside the tree hull ellipse but on a transparent texel left of the trunk.
    let corner = ScreenPoint {
        x: 640.0 - 19.0,
        y: 360.0 - 135.0,
    };
    assert_eq!(
        picking::resource(&client, corner),
        None,
        "transparent corner"
    );
    // On the opaque trunk.
    let trunk = ScreenPoint {
        x: 640.0,
        y: 360.0 - 129.0,
    };
    assert_eq!(
        picking::resource(&client, trunk),
        Some((tree.id, aoe_protocol::ResourceKind::Wood)),
        "opaque trunk"
    );
    client.canvas.remove();
}

use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
async fn siege_stone_scene_advances_every_native_cell_and_expires_at_impact() {
    use aoe_core::{Tick, TileRect, WorldPosition};
    let scene = PreparedScene::new(
        Camera {
            center: [10.0, 10.0],
            zoom: 1.0,
            viewport: [512.0; 2],
            focus_elevation_meters: 0.0,
        },
        Vec::new(),
    );
    let mut client = super::super::review_tests::client(&scene).await;
    client.config.tick_hz = 20;
    assert!(client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: Tick(100),
        region: TileRect::from_xywh(0, 0, 16, 16),
        disabled: false,
        tiles: vec![2; 256],
        overview: vec![],
    }));
    client.village.projectiles = vec![aoe_protocol::ProjectileState {
        launcher: None,
        chemistry: false,
        id: 1,
        attacker: None,
        from: WorldPosition::new(10_000, 10_000),
        to: WorldPosition::new(12_000, 12_000),
        launched: Tick(100),
        impact: Tick(140),
        kind: ProjectileKind::Stone,
    }];
    for phase in 0..60_u16 {
        let live = 100.0 + (f64::from(phase) + 0.5) / 60.0 * 20.0;
        let tick = live.floor() as u64;
        client.village.tick = tick;
        client.presentation.reset(20);
        assert!(client.presentation.receive(tick, 0.0));
        client.last_frame = live.fract() * 50.0;
        let mut units = Vec::new();
        append(&client, &scene, &mut units);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].kind, SceneUnitKind::Stone);
        assert_eq!(u16::from(units[0].facing) >> 3, phase % 30);
        assert!(units[0].elevation_meters > 1.0);
    }
    client.village.tick = 140;
    client.presentation.reset(20);
    client.presentation.receive(140, 0.0);
    client.last_frame = 0.0;
    let mut units = Vec::new();
    append(&client, &scene, &mut units);
    assert!(units.is_empty());
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn galley_bolt_is_drawn_as_the_bolt_actor_until_impact() {
    use aoe_core::{Tick, TileRect, WorldPosition};
    let scene = PreparedScene::new(
        Camera {
            center: [10.0, 10.0],
            zoom: 1.0,
            viewport: [512.0; 2],
            focus_elevation_meters: 0.0,
        },
        Vec::new(),
    );
    let mut client = super::super::review_tests::client(&scene).await;
    client.config.tick_hz = 20;
    assert!(client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: Tick(100),
        region: TileRect::from_xywh(0, 0, 16, 16),
        disabled: false,
        tiles: vec![2; 256],
        overview: vec![],
    }));
    client.village.tick = 105;
    client.village.projectiles = vec![aoe_protocol::ProjectileState {
        launcher: None,
        chemistry: false,
        id: 1,
        attacker: None,
        from: WorldPosition::new(10_000, 10_000),
        to: WorldPosition::new(12_000, 10_000),
        launched: Tick(100),
        impact: Tick(110),
        kind: ProjectileKind::Bolt,
    }];
    let mut units = Vec::new();
    append(&client, &scene, &mut units);
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].kind, SceneUnitKind::Bolt);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn fire_stream_uses_its_dat_lifetime_after_the_damage_tick() {
    use aoe_core::{Tick, TileRect, WorldPosition};
    let scene = PreparedScene::new(Camera::new([10.0, 10.0], [512.0; 2]), Vec::new());
    let mut client = super::super::review_tests::client(&scene).await;
    client.config.tick_hz = 20;
    assert!(client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: Tick(100),
        region: TileRect::from_xywh(0, 0, 16, 16),
        disabled: false,
        tiles: vec![2; 256],
        overview: vec![],
    }));
    client.village.projectile_particles.insert(
        1,
        aoe_protocol::ProjectileState {
            launcher: None,
            chemistry: false,
            id: 1,
            attacker: None,
            from: WorldPosition::new(10_000, 10_000),
            to: WorldPosition::new(12_000, 10_000),
            launched: Tick(100),
            impact: Tick(110),
            kind: ProjectileKind::Native(676),
        },
    );
    let flame = |tick, client: &mut Client| {
        client.village.tick = tick;
        let mut scene_units = Vec::new();
        append(client, &scene, &mut scene_units);
        scene_units
            .into_iter()
            .find(|unit| unit.kind == SceneUnitKind::FireStream)
    };
    let drawn = flame(118, &mut client).expect("the native flame is still burning");
    assert!(drawn.position[0] > 10.0 && drawn.position[0] < 12.0);
    assert!(flame(136, &mut client).is_none());
    client.canvas.remove();
}

fn unpack(packed: u8) -> (u8, u8) {
    (packed & 7, packed >> 3)
}

#[wasm_bindgen_test]
fn arrows_face_the_screen_direction_of_their_ground_path() {
    // A tile step along +x then -y reads as screen east; (dx - dy, dx + dy).
    let east = flight_facing([10.0, 10.0], [14.0, 6.0]);
    assert_eq!(
        unpack(east).0,
        2,
        "mirrored west row for an eastward flight"
    );
    let west = flight_facing([10.0, 10.0], [6.0, 14.0]);
    assert_eq!(unpack(west).0, 6);
    let south = flight_facing([10.0, 10.0], [14.0, 14.0]);
    assert_eq!(unpack(south).0, 0);
    let north = flight_facing([10.0, 10.0], [6.0, 6.0]);
    assert_eq!(unpack(north).0, 4);
    // A flight along the tile axis points between the cardinals.
    let along_x = flight_facing([10.0, 10.0], [14.0, 10.0]);
    assert_eq!(unpack(along_x).0, 1, "south-east, mirrored");
    let along_y = flight_facing([10.0, 10.0], [10.0, 14.0]);
    assert_eq!(unpack(along_y).0, 7, "south-west");
}

#[wasm_bindgen_test]
fn a_zero_length_flight_is_drawn_level_facing_south() {
    let packed = flight_facing([3.0, 3.0], [3.0, 3.0]);
    assert_eq!(unpack(packed).0, 0);
}

#[wasm_bindgen_test]
fn owner_review_native_projectiles_face_the_projected_flight() {
    // The DE arrow and bolt shafts appear at about 0°, 12°, 27°, 50° and
    // 90° over the first five headings. The other quadrants reflect those.
    for (to, row) in [
        ([4.0, -4.0], 0),
        ([4.0, -0.77], 1),
        ([4.0, 0.0], 2),
        ([4.0, 2.75], 3),
        ([4.0, 4.0], 4),
        ([0.0, 4.0], 6),
        ([-4.0, 4.0], 8),
        ([-4.0, 0.0], 10),
        ([-4.0, -4.0], 12),
        ([0.0, -4.0], 14),
    ] {
        assert_eq!(native_heading([0.0, 0.0], to), row, "flight to {to:?}");
    }
}

#[wasm_bindgen_test]
async fn owner_review_arrow_and_bolt_scene_actors_use_the_same_mapped_flight() {
    use aoe_core::{Tick, TileRect, WorldPosition};
    let scene = PreparedScene::new(Camera::new([10.0; 2], [512.0; 2]), Vec::new());
    let mut client = super::super::review_tests::client(&scene).await;
    client.village.tick = 105;
    assert!(client.fog.apply(aoe_protocol::FogState {
        revision: 1,
        tick: Tick(100),
        region: TileRect::from_xywh(0, 0, 16, 16),
        disabled: false,
        tiles: vec![2; 256],
        overview: vec![],
    }));
    for (id, kind, phase) in [
        (477, SceneUnitKind::NativeArrow, 5),
        (372, SceneUnitKind::ScorpionBolt, 0),
    ] {
        client.village.projectiles = vec![aoe_protocol::ProjectileState {
            launcher: None,
            chemistry: false,
            id: 1,
            attacker: None,
            from: WorldPosition::new(10_000, 10_000),
            to: WorldPosition::new(12_000, 10_000),
            launched: Tick(100),
            impact: Tick(110),
            kind: ProjectileKind::Native(id),
        }];
        let mut units = Vec::new();
        append(&client, &scene, &mut units);
        let shot = units.iter().find(|unit| unit.kind == kind).unwrap();
        assert_eq!(shot.facing, (phase << 4) | 2);
    }
    client.canvas.remove();
}

#[wasm_bindgen_test]
fn pitch_follows_the_tangent_including_elevation_and_tower_height() {
    let arrow = |t| flight(1.0, 1.0, 8.0, -0.25, t);
    assert_eq!(arrow(0.0), (1.0, 1.0));
    assert_eq!(arrow(0.5), (3.0, 0.0));
    assert_eq!(arrow(1.0), (1.0, -1.0));
    let phases = [0.0, 0.5, 1.0].map(|t| pitch(11, arrow(t).1));
    assert!(phases[0] < phases[1] && phases[1] < phases[2]);
    assert_eq!(phases[1], 5);
    assert_eq!(pitch(1, -8.0), 0);
    assert_eq!(flight(3.0, 3.0, 0.0, 0.2, 0.5), (3.0, 0.0));
    let tower = |t| flight(7.0, 1.0, 4.0, 0.1, t);
    assert_eq!(tower(0.0).0, 7.0);
    assert!(tower(0.0).1 < 0.0);
    assert_eq!(tower(1.0).0, 1.0);
}

#[wasm_bindgen_test]
fn launch_offset_rotates_with_the_weapon_and_stops_at_point_blank_range() {
    let from = [3.0, 4.0];
    let offset = [0.25, 0.5, 2.0];
    assert_eq!(muzzle(from, [6.0, 4.0], offset), [3.5, 4.25]);
    assert_eq!(muzzle(from, [3.0, 7.0], offset), [2.75, 4.5]);
    assert_eq!(muzzle(from, from, offset), from);
    assert_eq!(muzzle(from, [3.25, 4.0], offset), from);
}

#[wasm_bindgen_test]
fn volley_reuses_endpoint_heights_only_for_matching_paths() {
    use aoe_core::{Tick, WorldPosition};
    let shot = ProjectileState {
        launcher: None,
        chemistry: false,
        id: 1,
        attacker: None,
        from: WorldPosition::new(0, 0),
        to: WorldPosition::new(2048, 0),
        launched: Tick(1),
        impact: Tick(10),
        kind: ProjectileKind::Arrow,
    };
    let next = ProjectileState {
        id: 2,
        launched: Tick(2),
        ..shot
    };
    let moved = ProjectileState {
        to: WorldPosition::new(4096, 0),
        ..next
    };
    let calls = std::cell::Cell::new(0);
    let ground = |at: [f64; 2]| {
        calls.set(calls.get() + 1);
        at[0]
    };
    let mut slot = None;
    volley_path(&mut slot, &shot, None, &ground);
    assert_eq!(volley_path(&mut slot, &next, None, &ground).end_height, 3.0);
    assert_eq!(calls.get(), 2);
    assert_eq!(
        volley_path(&mut slot, &moved, None, &ground).end_height,
        5.0
    );
    assert_eq!(calls.get(), 4);
}

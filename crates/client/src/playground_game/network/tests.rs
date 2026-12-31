use super::*;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen(inline_js = "
export function stalled_probe(socket) {
  let sends = 0;
  Object.defineProperty(socket, 'bufferedAmount', { configurable: true, value: 1048576 });
  Object.defineProperty(socket, 'readyState', { configurable: true, value: 1 });
  socket.send = () => { sends++; };
  return () => { delete socket.readyState; return sends; };
}
")]
extern "C" {
    fn stalled_probe(socket: &WebSocket) -> js_sys::Function;
}

#[wasm_bindgen_test]
fn a_full_outgoing_socket_closes_without_sending_another_frame() {
    let socket = WebSocket::new("ws://127.0.0.1:18767").unwrap();
    let probe = stalled_probe(&socket);
    assert!(send_bytes(&socket, &[1]).is_err());
    assert_eq!(probe.call0(&JsValue::NULL).unwrap().as_f64(), Some(0.0));
    assert!(matches!(
        socket.ready_state(),
        WebSocket::CLOSING | WebSocket::CLOSED
    ));
}

#[wasm_bindgen_test]
fn incoming_frames_reject_text_and_oversize_before_copying_to_wasm() {
    // A numeric string must never become a typed-array allocation length.
    assert!(incoming_bytes(&JsValue::from_str("1073741824")).is_err());
    let oversized = js_sys::ArrayBuffer::new(aoe_protocol::GAMEPLAY_MAX_MESSAGE as u32 + 1);
    assert!(incoming_bytes(oversized.as_ref()).is_err());
    let buffer = js_sys::ArrayBuffer::new(3);
    js_sys::Uint8Array::new(&buffer).copy_from(&[1, 2, 3]);
    assert_eq!(incoming_bytes(buffer.as_ref()).unwrap(), [1, 2, 3]);
}

#[wasm_bindgen_test]
fn retiring_a_connection_detaches_and_drops_all_three_callbacks() {
    let socket = WebSocket::new("ws://127.0.0.1:18767").unwrap();
    let owner = Rc::new(());
    let opened = owner.clone();
    let onopen = Closure::<dyn FnMut(Event)>::new(move |_| {
        let _ = &opened;
    });
    let received = owner.clone();
    let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |_| {
        let _ = &received;
    });
    let closed = owner.clone();
    let onclose = Closure::<dyn FnMut(Event)>::new(move |_| {
        let _ = &closed;
    });
    socket.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    socket.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    let callbacks = ConnectionCallbacks {
        socket: socket.clone(),
        _onopen: onopen,
        _onmessage: onmessage,
        _onclose: onclose,
    };
    assert_eq!(Rc::strong_count(&owner), 4);
    drop(callbacks);
    assert_eq!(Rc::strong_count(&owner), 1);
    assert!(socket.onopen().is_none());
    assert!(socket.onmessage().is_none());
    assert!(socket.onclose().is_none());
    assert!(matches!(
        socket.ready_state(),
        WebSocket::CLOSING | WebSocket::CLOSED
    ));
}

#[wasm_bindgen_test]
fn a_large_native_volley_keeps_each_live_effect_until_it_expires() {
    use aoe_core::{Tick, WorldPosition};
    use aoe_protocol::{ProjectileKind, ProjectileState};
    let mut village = super::village::Village::default();
    let at = WorldPosition::new(1024, 1024);
    let shots: Vec<_> = (0..5000)
        .map(|id| ProjectileState {
            launcher: None,
            chemistry: false,
            id,
            attacker: None,
            from: at,
            to: at,
            launched: Tick(10),
            impact: Tick(20),
            kind: ProjectileKind::Native(676),
        })
        .collect();
    super::lifecycle::record_shots(&mut village, &shots, 11, 20);
    assert_eq!(village.projectile_particles.len(), shots.len());
    super::lifecycle::record_shots(&mut village, &[], 60, 20);
    assert!(village.projectile_particles.is_empty());
}

#[wasm_bindgen_test]
fn a_fog_revision_with_unchanged_pixels_refutes_animals_missing_from_the_new_view() {
    use aoe_core::{EntityId, Tick, TileCoord, TileRect, WorldPosition};
    use aoe_protocol::{AnimalKind, AnimalState, AnimalTask, FogState};

    let tile = TileCoord::new(8, 8);
    let state = |revision| FogState {
        revision,
        tick: Tick(revision),
        region: TileRect::from_xywh(tile.x, tile.y, 1, 1),
        tiles: vec![2],
        overview: vec![],
        disabled: false,
    };
    let mut fog = crate::fog::Fog::default();
    let mut village = super::village::Village::default();
    assert!(fog.apply(state(1)));
    village.remember_animals(vec![AnimalState {
        id: EntityId(21),
        kind: AnimalKind::Deer,
        owner: None,
        hp: 5,
        position: WorldPosition::from_tile_center(tile).unwrap(),
        task: AnimalTask::Idle,
        food_remaining: 140,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    }]);
    village.animal_revision = 2;
    village.remember_animals(Vec::new());

    assert!(!sightings::sync_fog(&mut village, &mut fog, state(2)));
    assert_eq!(village.animal_sightings.entries().count(), 0);
}

#[wasm_bindgen_test]
fn the_armies_counted_for_one_view_are_not_drawn_in_the_other() {
    let mut village = super::village::Village::default();
    village.forces = vec![(
        1,
        aoe_core::PlayerId(2),
        aoe_protocol::UnitKind::Knight,
        500,
    )];
    village.swap_sightings();
    assert!(village.forces.is_empty());
}

#[wasm_bindgen_test]
fn only_a_recent_alert_is_a_report_and_it_keeps_its_age() {
    use aoe_core::{AlertPlace, EntityId, Tick, TileCoord};
    use aoe_protocol::{AlertKind, AlertRole, HierarchyAlert};

    let alert = |kind: AlertKind, tick| HierarchyAlert {
        id: 1,
        kind,
        urgency: kind.urgency(),
        tick: Tick(tick),
        subject: Some(EntityId(3)),
        role: Some(AlertRole::Captain),
        place: AlertPlace {
            tile: TileCoord::new(10, 20),
            province: None,
        },
        text: "x".to_owned(),
    };
    // The old log of a reloaded game is no news.
    assert!(alerts::report_of(&alert(AlertKind::ManagerAttacked, 100), 5_000, 20).is_none());
    // A fresh one keeps the age it had when the message came.
    let (kind, place, label, age) =
        alerts::report_of(&alert(AlertKind::ManagerAttacked, 4_990), 5_000, 20).unwrap();
    assert_eq!(
        (kind, place, label.as_str(), age),
        ("attacked", [10.5, 20.5], "Captain attacked", 500)
    );
    assert!(alerts::report_of(&alert(AlertKind::OrderDone, 5_000), 5_000, 20).is_none());
}

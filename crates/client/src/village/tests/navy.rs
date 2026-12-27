use super::super::navy::boarding_cursor;
use aoe_protocol::UnitKind;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn board_cursor_requires_land_passengers_and_a_living_allied_transport_with_room() {
    assert_eq!(
        boarding_cursor(UnitKind::TransportShip, true, true, 0, 20, true),
        Some(12.0)
    );
    assert_eq!(
        boarding_cursor(UnitKind::TransportShip, true, true, 5, 20, true),
        Some(12.0)
    );
    assert_eq!(
        boarding_cursor(UnitKind::TransportShip, true, true, 20, 20, true),
        Some(3.0)
    );
    assert_eq!(
        boarding_cursor(UnitKind::TransportShip, false, true, 0, 20, true),
        None
    );
    assert_eq!(
        boarding_cursor(UnitKind::TransportShip, true, false, 0, 20, true),
        None
    );
    assert_eq!(
        boarding_cursor(UnitKind::TransportShip, true, true, 0, 20, false),
        None
    );
    for kind in [UnitKind::Villager, UnitKind::Galley, UnitKind::FishingShip] {
        assert_eq!(boarding_cursor(kind, true, true, 0, 20, true), None);
    }
}

#[wasm_bindgen_test]
fn auto_scout_button_counts_only_the_units_the_server_lets_scout() {
    use super::super::automation::tally;
    // (can_auto_scout, auto_scout, nothing left, waits): workers and fishers arrive as false.
    assert_eq!(
        tally([
            (true, false, false, false),
            (true, true, true, false),
            (true, true, false, true),
            (true, true, false, true),
            (true, false, false, false),
            (false, true, true, true),
            (false, false, false, false),
        ]),
        [5.0, 3.0, 1.0, 2.0]
    );
    assert_eq!(tally([(false, false, false, false)]), [0.0; 4]);
}

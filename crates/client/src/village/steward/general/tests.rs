use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn general_roster_separates_armies_from_opponents() {
    let mut status = GeneralStatus {
        order: Some(GeneralOrder::Defeat(PlayerId(7))),
        wanted: 3,
        queued: 2,
        released: 0,
        armies: [None; 10],
    };
    status.armies[0] = Some(aoe_core::GeneralArmy {
        captain: EntityId(9),
        soldiers: 33,
        state: ArmyState::PlayerOrder,
        engineer: true,
    });
    assert_eq!(
        values(EntityId(1), status, &[PlayerId(7)]),
        [-1., 1., 3., 2., 2., 7., 0., 1., 9., 33., 4., 1., 7.]
    );
    status.wanted = 1;
    status.queued = 0;
    status.released = 2;
    assert_eq!(values(EntityId(1), status, &[])[3], 2.);
}

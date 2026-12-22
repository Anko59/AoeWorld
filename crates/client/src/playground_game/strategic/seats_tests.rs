use super::*;
use aoe_core::TileCoord;
use aoe_protocol::{Age, GOVERNOR_TOWNS, GarrisonUnitState, GovernorReport};
use wasm_bindgen_test::wasm_bindgen_test;

fn occupant(id: u32, kind: UnitKind) -> GarrisonUnitState {
    GarrisonUnitState {
        id: EntityId(id),
        kind,
        hp: 50,
        max_hp: 50,
        steward: None,
        vassal: None,
        governor: (kind == UnitKind::Governor).then_some(GovernorReport {
            province: 7,
            stewards: 4,
            vassals: 0,
            held_by_king: false,
            intent: None,
            capacity: 6,
            towns: [None; GOVERNOR_TOWNS],
            castle: None,
            income: [90, 80, 70, 60],
        }),
    }
}

#[wasm_bindgen_test]
fn a_town_center_reports_its_steward_and_its_governor() {
    let town = GameplayBuildingState {
        id: EntityId(5),
        player: PlayerId(0),
        kind: BuildingKind::TownCenter,
        footprint: TileRect {
            min: TileCoord::new(10, 10),
            max: TileCoord::new(14, 14),
        },
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 2400,
        max_hp: 2400,
        los: 8,
        food_remaining: None,
        production_queue: vec![],
        last_hit: None,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        garrison: vec![
            occupant(8, UnitKind::Steward),
            occupant(9, UnitKind::Governor),
            occupant(10, UnitKind::Villager),
        ],
        bridge_span: None,
        age: Age::Castle,
    };
    let [x, y] = village::building_center(&town);
    let rows = records(std::slice::from_ref(&town), &[], PlayerId(0), Some(town.id));
    assert_eq!(
        rows,
        [
            // The selected building marks its manager; a Governor's last
            // number stays the stone.
            [0.0, 5.0, 8.0, x, y, -1.0, 100.0, 0.0, 0.0, 1.0],
            [2.0, 5.0, 9.0, x, y, 4.0, 90.0, 80.0, 70.0, 60.0],
        ]
        .concat()
    );
    assert!(records(&[town], &[], PlayerId(1), None).is_empty());
}

#[wasm_bindgen_test]
fn men_are_only_missed_well_inside_the_streamed_ground() {
    let size = [1000, 1000];
    assert!(watched(None, size).is_empty());
    let middle = TileRect::from_xywh(100, 200, 512, 512);
    assert_eq!(watched(Some(middle), size), [104.0, 204.0, 608.0, 708.0]);
    // The end of the map is no edge of the stream.
    let corner = TileRect::from_xywh(0, 488, 512, 512);
    assert_eq!(watched(Some(corner), size), [0.0, 492.0, 508.0, 1000.0]);
}

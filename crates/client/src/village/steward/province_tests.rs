use super::*;
use aoe_core::{EntityId, GovernorStop, PlayerId, ResourceKind, TileCoord, TileRect};
use aoe_protocol::{Age, GarrisonUnitState, StewardReport};
use serde_json::{Value, json};
use wasm_bindgen_test::wasm_bindgen_test;

fn building(id: u32, kind: BuildingKind, x: i32) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(id),
        player: PlayerId(0),
        kind,
        footprint: TileRect {
            min: TileCoord::new(x, 10),
            max: TileCoord::new(x + 4, 14),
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
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
        age: Age::Castle,
    }
}

fn steward(id: u32, managed: u16) -> GarrisonUnitState {
    GarrisonUnitState {
        id: EntityId(id),
        kind: UnitKind::Steward,
        hp: 50,
        max_hp: 50,
        steward: Some(StewardReport {
            weights: [100, 0, 0, 0],
            cap: 100,
            training: true,
            managed,
            residents: managed,
            wait: StewardWait::Growing,
        }),
        vassal: None,
        governor: None,
    }
}

fn report(towns: &[u32], castle: Option<u32>) -> GovernorReport {
    let mut named = [None; aoe_protocol::GOVERNOR_TOWNS];
    for (slot, id) in named.iter_mut().zip(towns) {
        *slot = Some(EntityId(*id));
    }
    GovernorReport {
        province: 7,
        stewards: 2,
        vassals: 0,
        held_by_king: false,
        intent: None,
        capacity: 4,
        towns: named,
        castle: castle.map(EntityId),
        income: [300, 120, 0, 0],
        stops: [
            None,
            Some(GovernorStop::Short(ResourceKind::Stone)),
            None,
            Some(GovernorStop::Danger),
        ],
    }
}

#[wasm_bindgen_test]
fn the_view_joins_the_named_towns_with_their_stewards_and_leaves_out_other_buildings() {
    let mut staffed = building(3, BuildingKind::TownCenter, 0);
    staffed.garrison.push(steward(30, 64));
    let mut growing = building(4, BuildingKind::TownCenter, 70);
    growing
        .production_queue
        .push(aoe_protocol::ProductionState {
            id: 1,
            kind: aoe_protocol::ProductionKind::Unit(UnitKind::Steward),
            progress_ticks: 0,
            total_ticks: 100,
        });
    let bare = building(5, BuildingKind::TownCenter, 140);
    let barracks = building(6, BuildingKind::Barracks, 150);
    let world = [staffed, growing, bare, barracks];
    let view: Value = serde_json::from_str(&describe(
        report(&[3, 4, 5, 6, 99], None),
        &world,
        "own judgement",
    ))
    .unwrap_or(Value::Null);
    assert_eq!(view["capacity"], 4);
    assert_eq!(view["income"], json!([300, 120, 0, 0]));
    assert_eq!(
        view["waits"],
        json!([
            "Cannot build a Town Center: not enough stone",
            "Cannot build an Outpost: enemies are near the site"
        ])
    );
    let towns = &view["towns"];
    assert_eq!(
        towns.as_array().map_or(0, Vec::len),
        3,
        "only living Town Centers of the world"
    );
    assert_eq!(
        (towns[0]["seated"].clone(), towns[0]["managed"].clone()),
        (json!(true), json!(64))
    );
    assert_eq!(
        (towns[1]["seated"].clone(), towns[1]["training"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(
        (towns[2]["seated"].clone(), towns[2]["queueFree"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(towns[2]["x"], 140);
    assert!(view["vassal"].is_null());
}

#[wasm_bindgen_test]
fn the_castle_shows_a_seated_or_a_training_vassal() {
    let mut castle = building(8, BuildingKind::Castle, 40);
    castle.production_queue.push(aoe_protocol::ProductionState {
        id: 1,
        kind: aoe_protocol::ProductionKind::Unit(UnitKind::Vassal),
        progress_ticks: 0,
        total_ticks: 100,
    });
    let view: Value =
        serde_json::from_str(&describe(report(&[], Some(8)), &[castle], "")).unwrap_or(Value::Null);
    assert_eq!(view["vassal"]["castle"], 8);
    assert_eq!(view["vassal"]["training"], true);
    assert_eq!(view["vassal"]["seated"], false);
}

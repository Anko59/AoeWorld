use super::*;

fn fishing_frame(w: i32, h: i32, kind: ResourceKind, amount: u16) -> GameplayServerMessage {
    let mut trap = building();
    trap.kind = BuildingKind::FishTrap;
    trap.footprint = TileRect::new(TileCoord::new(5, 5), TileCoord::new(5 + w, 5 + h));
    trap.production_queue.clear();
    trap.food_remaining = Some(444);
    let mut ship = unit();
    ship.kind = UnitKind::FishingShip;
    ship.task = UnitTask::Idle;
    ship.moving = false;
    ship.gathering = None;
    ship.carried = Some(CarriedResource { kind, amount });
    GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(3),
        units: vec![ship],
        players: vec![],
        buildings: vec![trap],
    }
}

fn assert_intact(mut message: GameplayServerMessage) {
    let original = message.clone();
    assert!(sanitize_gameplay_server(&mut message).is_empty());
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), original);
}

#[test]
fn traps_keep_their_dat_and_standard_footprints() {
    for side in [1, 2] {
        assert_intact(fishing_frame(side, side, ResourceKind::Food, 15));
    }
}

#[test]
fn stopped_ships_keep_upgraded_and_civilisation_food_loads() {
    for amount in [15, 20, 25, 30, 35, 40] {
        assert_intact(fishing_frame(2, 2, ResourceKind::Food, amount));
    }
    assert_intact(fishing_frame(1, 1, ResourceKind::Food, 25));
}

#[test]
fn malformed_traps_and_invalid_ship_loads_still_fail_both_directions() {
    for message in [
        fishing_frame(1, 2, ResourceKind::Food, 15),
        fishing_frame(2, 1, ResourceKind::Food, 15),
        fishing_frame(3, 3, ResourceKind::Food, 15),
        fishing_frame(2, 2, ResourceKind::Wood, 15),
        fishing_frame(2, 2, ResourceKind::Food, 0),
        fishing_frame(2, 2, ResourceKind::Food, 41),
    ] {
        assert!(encode_gameplay_server(&message).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    }
}

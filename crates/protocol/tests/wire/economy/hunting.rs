use super::*;

fn hunter_load(amount: u16, task: UnitTask) -> GameplayServerMessage {
    let mut worker = unit();
    worker.carried = Some(CarriedResource {
        kind: ResourceKind::Food,
        amount,
    });
    worker.gathering = (task != UnitTask::Idle).then_some(ResourceKind::Food);
    worker.task = task;
    worker.moving = task != UnitTask::Idle;
    GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(3),
        units: vec![worker],
        players: vec![],
        buildings: vec![],
    }
}

#[test]
fn hunter_food_loads_roundtrip_up_to_current_dat_limit_even_after_stop() {
    for task in [UnitTask::Hunting, UnitTask::Returning, UnitTask::Idle] {
        for amount in [35, 45, 67] {
            let message = hunter_load(amount, task);
            let bytes = encode_gameplay_server(&message).unwrap();
            assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
        }
        let too_much = hunter_load(68, task);
        assert!(encode_gameplay_server(&too_much).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&too_much).unwrap()).is_err());
    }
}

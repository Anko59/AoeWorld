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
fn seat_upgraded_hunter_loads_roundtrip_even_after_stop() {
    for task in [UnitTask::Hunting, UnitTask::Returning, UnitTask::Idle] {
        for amount in [35, 45, 67, 68, u16::MAX] {
            let message = hunter_load(amount, task);
            let bytes = encode_gameplay_server(&message).unwrap();
            assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
        }
        let empty = hunter_load(0, task);
        assert!(encode_gameplay_server(&empty).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&empty).unwrap()).is_err());
    }
}

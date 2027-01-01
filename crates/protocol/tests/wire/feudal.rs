//! Appended enum values and larger Wheelbarrow loads pin the current wire.
use aoe_core::Tick;
use aoe_protocol::*;

#[test]
fn seat_specific_research_and_wheelbarrow_loads_round_trip() {
    let player = GameplayPlayerState {
        reserve: Default::default(),
        stockpile: Stockpile::default(),
        population_used: 1,
        researched: Tech::DoubleBitAxe.bit(),
        ..super::player()
    };
    let mut snapshot = GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(1),
        units: vec![],
        players: vec![player],
        buildings: vec![],
    };
    let bytes = encode_gameplay_server(&snapshot).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), snapshot);
    let GameplayServerMessage::Snapshot { units, players, .. } = &mut snapshot else {
        unreachable!()
    };
    players[0].age = Age::Feudal;
    players[0].researched |= Tech::FeudalAge.bit() | Tech::Wheelbarrow.bit();
    units.push(GameplayUnitState {
        facing: 0,
        task: UnitTask::Returning,
        carried: Some(CarriedResource {
            kind: ResourceKind::Wood,
            amount: 13,
        }),
        gathering: Some(ResourceKind::Wood),
        ..super::villager(1)
    });
    let bytes = encode_gameplay_server(&snapshot).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), snapshot);
}

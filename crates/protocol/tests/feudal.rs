//! Appended enum values and larger Wheelbarrow loads pin the current wire.
use aoe_core::{EntityId, Tick};
use aoe_protocol::*;

#[test]
fn dark_players_cannot_claim_feudal_techs_and_wheelbarrow_loads_round_trip() {
    use aoe_core::{PlayerId, WorldPosition};
    let player = GameplayPlayerState {
        player: PlayerId(0),
        stockpile: Stockpile::default(),
        population_used: 1,
        population_cap: 5,
        age: Age::Dark,
        researched: Tech::DoubleBitAxe.bit(),
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::COUNT],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        research_discounts: Vec::new(),
        spies: Default::default(),
        market_prices: aoe_protocol::MarketPrices::default(),
    };
    let mut snapshot = GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(1),
        units: vec![],
        players: vec![player],
        buildings: vec![],
    };
    assert!(encode_gameplay_server(&snapshot).is_err());
    let GameplayServerMessage::Snapshot { units, players, .. } = &mut snapshot else {
        unreachable!()
    };
    players[0].age = Age::Feudal;
    players[0].researched |= Tech::FeudalAge.bit() | Tech::Wheelbarrow.bit();
    units.push(GameplayUnitState {
        id: EntityId(1),
        player: PlayerId(0),
        position: WorldPosition::new(1024, 1024),
        moving: false,
        planning: false,
        facing: 0,
        kind: UnitKind::Villager,
        task: UnitTask::Returning,
        carried: Some(CarriedResource {
            kind: ResourceKind::Wood,
            amount: 13,
        }),
        gathering: Some(ResourceKind::Wood),
        hp: 25,
        max_hp: 25,
        attack_target: None,
        last_hit: None,
        death_tick: None,
        hunt_target: None,
        death_hunt: None,
        auto_scout: false,
        can_auto_scout: false,
        sergeant: false,
        cargo: 0,
        native_action: None,
        home_castle: None,
        managed_by: None,
        commanded_by: None,
        general: None,
        stance: Default::default(),
    });
    let bytes = encode_gameplay_server(&snapshot).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), snapshot);
}
